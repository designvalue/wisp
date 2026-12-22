//! Calendars (FR-18.01, FR-04.09): connect the macOS calendar store, an ICS
//! link, Google Calendar or Microsoft 365, read-only. Off until the user
//! connects one.
//!
//! - Upcoming events are synced every 10 minutes (12 hours back, 14 days
//!   ahead) into the encrypted database, with the invite's agenda (its
//!   description without the joining block; ADR 0017).
//! - Secrets (ICS links, sign-in tokens) are kept in the system keychain.
//! - Events give recordings their titles, let detection name the meeting,
//!   offer attendee names when naming speakers (never applied on their
//!   own), and give summaries made on this computer the agenda and names as
//!   background. Calendar data is never sent to cloud AI or shared over MCP.

use std::sync::Mutex;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use wisp_calendar::{oauth, Attendee, CalendarError};
use wisp_storage::CalendarEvent;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub const EVENT: &str = "calendar://changed";
const SETTING_SOURCES: &str = "calendar.sources";
const KEYCHAIN_SERVICE: &str = "org.wisp.desktop";
const SYNC_EVERY: Duration = Duration::from_secs(10 * 60);
const BACK: chrono::Duration = chrono::Duration::hours(12);
const AHEAD: chrono::Duration = chrono::Duration::days(14);
/// A recording that starts this long before an event belongs to it.
const EARLY: chrono::Duration = chrono::Duration::minutes(10);

/// One sync at a time.
static SYNCING: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: String,
    /// `macos`, `ics`, `google` or `microsoft`.
    pub kind: String,
    /// "Mac Calendar", the link's name, or the signed-in account.
    pub name: String,
    pub enabled: bool,
    pub last_sync: Option<String>,
    pub error: Option<String>,
    #[serde(default)]
    pub events: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarStatus {
    pub sources: Vec<Source>,
    /// This computer has a system calendar Wisp can read (macOS).
    pub system_available: bool,
    /// `granted`, `notAsked`, `denied`, or null off macOS.
    pub system_access: Option<String>,
    /// Google / Microsoft sign-in can run: an app registration is built in
    /// or the user added their own.
    pub google_available: bool,
    pub microsoft_available: bool,
    /// `builtIn`, `own` (added in Settings) or `none`.
    pub google_setup: &'static str,
    pub microsoft_setup: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Upcoming {
    pub id: String,
    pub title: String,
    pub starts_at: String,
    pub ends_at: String,
    pub all_day: bool,
    pub location: Option<String>,
    pub join_url: Option<String>,
    pub attendees: Vec<Attendee>,
    pub calendar: String,
    pub source: String,
    pub agenda: Option<String>,
}

/// Everyone in a meeting, from what Wisp knows: its speakers first (with
/// the names you gave them and how much they said), then people the call
/// app showed, then the calendar invite. One entry per person.
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MeetingPeople {
    /// The calendar event the meeting was recorded during, if any.
    pub event_title: Option<String>,
    pub agenda: Option<String>,
    pub people: Vec<Person>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub name: String,
    pub email: Option<String>,
    /// The transcript speaker this is, when it spoke.
    pub speaker_id: Option<String>,
    pub lines: usize,
    /// Shown in the call app during the meeting.
    pub in_call: bool,
    pub invited: bool,
    pub organizer: bool,
    pub is_you: bool,
}

// ---- configuration ---------------------------------------------------------------------------

/// Sign-in app registrations, set when the build is made (release secrets)
/// or, for development, in the environment.
fn build_or_env(name: &str, built: Option<&'static str>) -> Option<String> {
    std::env::var(name).ok().or(built.map(str::to_string)).filter(|s| !s.trim().is_empty())
}

/// The setup guide for registering your own sign-in apps.
const SETUP_GUIDE: &str = "https://github.com/designvalue/wisp/blob/main/docs/CALENDAR-SETUP.md";
/// Where each provider's sign-in app is created (Settings → Calendars setup steps).
const GOOGLE_CONSOLE: &str = "https://console.cloud.google.com/projectcreate";
const MICROSOFT_ENTRA: &str = "https://entra.microsoft.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade";

/// The fixed pages the setup steps may open: the full guide or a provider's console.
fn guide_url(page: &str) -> Option<&'static str> {
    match page {
        "guide" => Some(SETUP_GUIDE),
        "google" => Some(GOOGLE_CONSOLE),
        "microsoft" => Some(MICROSOFT_ENTRA),
        _ => None,
    }
}

/// An app registration the user added in Settings (builds without one built in).
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OwnApp {
    client_id: String,
    client_secret: Option<String>,
}

fn app_entry(kind: &str) -> AppResult<keyring::Entry> {
    keyring::Entry::new(KEYCHAIN_SERVICE, &format!("calendar-app:{kind}")).map_err(|e| AppError::msg(e.to_string()))
}

fn own_app(kind: &str) -> Option<OwnApp> {
    app_entry(kind).ok()?.get_password().ok().and_then(|s| serde_json::from_str(&s).ok())
}

fn built_in_google() -> Option<(String, Option<String>)> {
    let id = build_or_env("WISP_GOOGLE_CLIENT_ID", option_env!("WISP_GOOGLE_CLIENT_ID"))?;
    Some((id, build_or_env("WISP_GOOGLE_CLIENT_SECRET", option_env!("WISP_GOOGLE_CLIENT_SECRET"))))
}

fn built_in_microsoft() -> Option<String> {
    build_or_env("WISP_MICROSOFT_CLIENT_ID", option_env!("WISP_MICROSOFT_CLIENT_ID"))
}

fn google() -> Option<oauth::Provider> {
    let (id, secret) = built_in_google().or_else(|| own_app("google").map(|a| (a.client_id, a.client_secret)))?;
    Some(wisp_calendar::google::provider(id, secret))
}

fn microsoft() -> Option<oauth::Provider> {
    Some(wisp_calendar::microsoft::provider(built_in_microsoft().or_else(|| own_app("microsoft").map(|a| a.client_id))?))
}

fn setup(built_in: bool, kind: &str) -> &'static str {
    if built_in {
        "builtIn"
    } else if own_app(kind).is_some() {
        "own"
    } else {
        "none"
    }
}

/// Checks an app registration's shape before it's saved.
fn check_app(kind: &str, client_id: &str, client_secret: Option<&str>) -> AppResult<()> {
    let ok_chars = |s: &str| !s.is_empty() && s.len() <= 200 && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.~".contains(c));
    match kind {
        "google" => {
            if !(client_id.ends_with(".apps.googleusercontent.com") && ok_chars(client_id)) {
                return Err(AppError::msg("A Google client ID ends in .apps.googleusercontent.com. Copy it from the Desktop app client you created."));
            }
            if client_secret.is_some_and(|s| !ok_chars(s)) {
                return Err(AppError::msg("That client secret doesn't look right. Copy it again from the same client."));
            }
        }
        "microsoft" => {
            let parts: Vec<&str> = client_id.split('-').collect();
            let lens = [8, 4, 4, 4, 12];
            let guid = parts.len() == 5 && parts.iter().zip(lens).all(|(p, n)| p.len() == n && p.chars().all(|c| c.is_ascii_hexdigit()));
            if !guid {
                return Err(AppError::msg("A Microsoft application (client) ID looks like 1a2b3c4d-…-…: copy it from the app's Overview page."));
            }
        }
        _ => return Err(AppError::msg("Unknown calendar type")),
    }
    Ok(())
}

/// Saves the user's own Google or Microsoft app registration (keychain).
pub fn set_app(state: &AppState, kind: &str, client_id: &str, client_secret: Option<&str>) -> AppResult<CalendarStatus> {
    let client_id = client_id.trim();
    let client_secret = client_secret.map(str::trim).filter(|s| !s.is_empty());
    check_app(kind, client_id, client_secret)?;
    let app = OwnApp { client_id: client_id.into(), client_secret: if kind == "google" { client_secret.map(Into::into) } else { None } };
    let text = serde_json::to_string(&app).map_err(|e| AppError::msg(e.to_string()))?;
    app_entry(kind)?.set_password(&text).map_err(|e| AppError::msg(format!("Couldn't save to the system keychain: {e}")))?;
    Ok(status(state))
}

pub fn clear_app(state: &AppState, kind: &str) -> AppResult<CalendarStatus> {
    if let Ok(e) = app_entry(kind) {
        let _ = e.delete_credential();
    }
    Ok(status(state))
}

pub fn open_guide(page: &str) -> AppResult<()> {
    let url = guide_url(page).ok_or_else(|| AppError::msg("Unknown page"))?;
    open_in_browser(url).map_err(AppError::msg)
}

fn sources(state: &AppState) -> Vec<Source> {
    state
        .db()
        .ok()
        .and_then(|db| db.get_setting(SETTING_SOURCES).ok().flatten())
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

fn save_sources(state: &AppState, list: &[Source]) -> AppResult<()> {
    state.db()?.set_setting(SETTING_SOURCES, &serde_json::to_value(list).map_err(|e| AppError::msg(e.to_string()))?)?;
    Ok(())
}

fn update_source(state: &AppState, id: &str, f: impl FnOnce(&mut Source)) -> AppResult<()> {
    let mut list = sources(state);
    if let Some(s) = list.iter_mut().find(|s| s.id == id) {
        f(s);
    }
    save_sources(state, &list)
}

fn secret(id: &str) -> AppResult<keyring::Entry> {
    keyring::Entry::new(KEYCHAIN_SERVICE, &format!("calendar:{id}")).map_err(|e| AppError::msg(e.to_string()))
}

fn load_secret<T: serde::de::DeserializeOwned>(id: &str) -> Option<T> {
    secret(id).ok()?.get_password().ok().and_then(|s| serde_json::from_str(&s).ok())
}

fn store_secret<T: Serialize>(id: &str, value: &T) -> AppResult<()> {
    let text = serde_json::to_string(value).map_err(|e| AppError::msg(e.to_string()))?;
    secret(id)?.set_password(&text).map_err(|e| AppError::msg(format!("Couldn't save to the system keychain: {e}")))
}

fn delete_secret(id: &str) {
    if let Ok(e) = secret(id) {
        let _ = e.delete_credential();
    }
}

fn new_source_id(kind: &str) -> AppResult<String> {
    Ok(format!("{kind}-{}", wisp_cloud::chatgpt::token(6).map_err(AppError::msg)?))
}

#[derive(Serialize, Deserialize)]
struct IcsSecret {
    url: String,
}

fn cal_err(e: CalendarError) -> AppError {
    AppError::msg(e.to_string())
}

fn system_access() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        Some(
            match wisp_calendar::macos::access() {
                wisp_calendar::macos::Access::Granted => "granted",
                wisp_calendar::macos::Access::NotAsked => "notAsked",
                wisp_calendar::macos::Access::Denied => "denied",
            }
            .into(),
        )
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

pub fn status(state: &AppState) -> CalendarStatus {
    CalendarStatus {
        sources: sources(state),
        system_available: cfg!(target_os = "macos"),
        system_access: system_access(),
        google_available: google().is_some(),
        microsoft_available: microsoft().is_some(),
        google_setup: setup(built_in_google().is_some(), "google"),
        microsoft_setup: setup(built_in_microsoft().is_some(), "microsoft"),
    }
}

fn changed(app: &AppHandle) {
    let _ = app.emit(EVENT, status(&app.state::<AppState>()));
}

// ---- syncing ---------------------------------------------------------------------------------

/// A token that works, renewing (and saving) it when needed.
fn access_token(id: &str, provider: &oauth::Provider) -> AppResult<String> {
    let tokens: oauth::Tokens = load_secret(id).ok_or_else(|| AppError::msg("Sign-in expired. Connect the calendar again."))?;
    if tokens.fresh() {
        return Ok(tokens.access_token);
    }
    let renewed = oauth::refresh(provider, &tokens).map_err(cal_err)?;
    store_secret(id, &renewed)?;
    Ok(renewed.access_token)
}

fn fetch(source: &Source, from: DateTime<Utc>, to: DateTime<Utc>) -> AppResult<Vec<wisp_calendar::Event>> {
    match source.kind.as_str() {
        #[cfg(target_os = "macos")]
        "macos" => wisp_calendar::macos::events(from, to).map_err(cal_err),
        "ics" => {
            let s: IcsSecret = load_secret(&source.id).ok_or_else(|| AppError::msg("The calendar link is missing. Add it again."))?;
            let text = wisp_calendar::ics::fetch(&s.url).map_err(cal_err)?;
            wisp_calendar::ics::parse(&text, from, to, &source.name).map_err(cal_err)
        }
        kind @ ("google" | "microsoft") => {
            let provider = if kind == "google" { google() } else { microsoft() }.ok_or_else(|| AppError::msg("This build of Wisp can't sign in to this calendar."))?;
            let read = |token: &str| if kind == "google" { wisp_calendar::google::events(token, from, to) } else { wisp_calendar::microsoft::events(token, from, to) };
            let token = access_token(&source.id, &provider)?;
            match read(&token) {
                Err(CalendarError::Unauthorized) => {
                    // The access token was revoked early; renew once.
                    let tokens: oauth::Tokens = load_secret(&source.id).ok_or_else(|| AppError::msg("Sign-in expired. Connect the calendar again."))?;
                    let renewed = oauth::refresh(&provider, &tokens).map_err(cal_err)?;
                    store_secret(&source.id, &renewed)?;
                    read(&renewed.access_token).map_err(cal_err)
                }
                other => other.map_err(cal_err),
            }
        }
        other => Err(AppError::msg(format!("Unknown calendar type {other}"))),
    }
}

fn to_rows(source_id: &str, events: &[wisp_calendar::Event]) -> Vec<CalendarEvent> {
    events
        .iter()
        .map(|e| CalendarEvent {
            id: String::new(),
            source_id: source_id.into(),
            uid: e.uid.clone(),
            title: e.title.clone(),
            starts_at: e.start.to_rfc3339(),
            ends_at: e.end.to_rfc3339(),
            all_day: e.all_day,
            location: e.location.clone(),
            join_url: e.join_url.clone(),
            attendees: serde_json::to_string(&e.attendees).unwrap_or_else(|_| "[]".into()),
            calendar: e.calendar.clone(),
            agenda: e.agenda.clone(),
        })
        .collect()
}

fn sync_one(state: &AppState, source: &Source) {
    let now = Utc::now();
    let result = fetch(source, now - BACK, now + AHEAD);
    let (error, count) = match result {
        Ok(events) => {
            let rows = to_rows(&source.id, &events);
            match state.db().and_then(|db| db.replace_calendar_events(&source.id, &rows).map_err(Into::into)) {
                Ok(()) => (None, rows.len()),
                Err(e) => (Some(e.to_string()), source.events),
            }
        }
        Err(e) => {
            tracing::warn!(source = %source.kind, error = %e, "calendar sync failed");
            (Some(e.to_string()), source.events)
        }
    };
    let _ = update_source(state, &source.id, |s| {
        if error.is_none() {
            s.last_sync = Some(Utc::now().to_rfc3339());
        }
        s.error = error;
        s.events = count;
    });
}

/// Syncs every enabled calendar (or one). Blocking.
pub fn sync(app: &AppHandle, only: Option<&str>) {
    let _one = SYNCING.lock().unwrap_or_else(|e| e.into_inner());
    let state = app.state::<AppState>();
    for s in sources(&state).into_iter().filter(|s| s.enabled && only.is_none_or(|o| o == s.id)) {
        sync_one(&state, &s);
    }
    changed(app);
}

/// Syncs in the background now, then every 10 minutes.
pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(20));
        loop {
            if !sources(&app.state::<AppState>()).is_empty() {
                sync(&app, None);
            }
            std::thread::sleep(SYNC_EVERY);
        }
    });
}

// ---- connecting ------------------------------------------------------------------------------

fn add_source(app: &AppHandle, source: Source) -> AppResult<CalendarStatus> {
    let state = app.state::<AppState>();
    let mut list = sources(&state);
    list.retain(|s| s.id != source.id);
    let id = source.id.clone();
    let detail = format!("Connected a calendar: {}", source.name);
    list.push(source);
    save_sources(&state, &list)?;
    state.db()?.log_privacy_event("calendar_connected", None, Some(&detail))?;
    sync(app, Some(&id));
    Ok(status(&state))
}

/// The Mac's own calendars (asks macOS for access once).
pub fn connect_system(app: &AppHandle) -> AppResult<CalendarStatus> {
    #[cfg(target_os = "macos")]
    {
        if !wisp_calendar::macos::request_access() {
            // Still "not asked": macOS refused without showing its prompt,
            // which happens when Wisp was started from a terminal.
            if wisp_calendar::macos::access() == wisp_calendar::macos::Access::NotAsked {
                return Err(AppError::msg("macOS didn't show the calendar permission prompt. Quit Wisp, open it from Applications or the Dock, and try again."));
            }
            return Err(AppError::msg("Wisp wasn't given calendar access. Allow it in System Settings → Privacy & Security → Calendars, then try again."));
        }
        add_source(app, Source { id: "macos".into(), kind: "macos".into(), name: "Mac Calendar".into(), enabled: true, last_sync: None, error: None, events: 0 })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        Err(AppError::msg("The system calendar is only available on macOS. Use a calendar link or sign in instead."))
    }
}

/// An ICS link. Checked by downloading it before it's saved.
pub fn add_link(app: &AppHandle, name: &str, url: &str) -> AppResult<CalendarStatus> {
    let url = wisp_calendar::ics::normalize_url(url).map_err(cal_err)?;
    let name = wisp_calendar::clean(name, 60);
    let name = if name.is_empty() { "Calendar link".to_string() } else { name };
    let text = wisp_calendar::ics::fetch(&url).map_err(cal_err)?;
    let now = Utc::now();
    wisp_calendar::ics::parse(&text, now - BACK, now + AHEAD, &name).map_err(cal_err)?;
    let id = new_source_id("ics")?;
    store_secret(&id, &IcsSecret { url })?;
    add_source(app, Source { id, kind: "ics".into(), name, enabled: true, last_sync: None, error: None, events: 0 })
}

pub fn open_in_browser(url: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let mut cmd = std::process::Command::new("open");
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = std::process::Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut cmd = std::process::Command::new("xdg-open");
    cmd.arg(url).spawn().map(|_| ()).map_err(|e| format!("Could not open the browser: {e}"))
}

/// Google or Microsoft: browser sign-in, then a first sync. Blocking.
pub fn sign_in(app: &AppHandle, kind: &str) -> AppResult<CalendarStatus> {
    let provider = match kind {
        "google" => google(),
        "microsoft" => microsoft(),
        _ => None,
    }
    .ok_or_else(|| AppError::msg("Add your app's client ID first (Settings → Tools)."))?;
    let tokens = oauth::sign_in(&provider, open_in_browser).map_err(cal_err)?;
    let account = if kind == "google" { wisp_calendar::google::account(&tokens.access_token) } else { wisp_calendar::microsoft::account(&tokens.access_token) }.map_err(cal_err)?;
    let account = wisp_calendar::clean(&account, 120);
    // Signing in to the same account again replaces it.
    let state = app.state::<AppState>();
    let id = sources(&state).into_iter().find(|s| s.kind == kind && s.name.eq_ignore_ascii_case(&account)).map(|s| s.id).map_or_else(|| new_source_id(kind), Ok)?;
    store_secret(&id, &tokens)?;
    add_source(app, Source { id, kind: kind.into(), name: account, enabled: true, last_sync: None, error: None, events: 0 })
}

pub fn remove(app: &AppHandle, id: &str) -> AppResult<CalendarStatus> {
    let state = app.state::<AppState>();
    let mut list = sources(&state);
    let Some(pos) = list.iter().position(|s| s.id == id) else { return Ok(status(&state)) };
    let gone = list.remove(pos);
    save_sources(&state, &list)?;
    delete_secret(id);
    let db = state.db()?;
    db.delete_calendar_source(id)?;
    db.log_privacy_event("calendar_disconnected", None, Some(&format!("Disconnected a calendar: {}", gone.name)))?;
    drop(db);
    changed(app);
    Ok(status(&state))
}

pub fn set_enabled(app: &AppHandle, id: &str, enabled: bool) -> AppResult<CalendarStatus> {
    let state = app.state::<AppState>();
    update_source(&state, id, |s| s.enabled = enabled)?;
    if !enabled {
        state.db()?.delete_calendar_source(id)?;
        changed(app);
    } else {
        sync(app, Some(id));
    }
    Ok(status(&state))
}

// ---- using events ----------------------------------------------------------------------------

fn parse_attendees(json: &str) -> Vec<Attendee> {
    serde_json::from_str(json).unwrap_or_default()
}

/// Events between now and `days` ahead (and ones still running), with the
/// same meeting from two connected calendars shown once.
pub fn upcoming(state: &AppState, days: i64) -> AppResult<Vec<Upcoming>> {
    let now = Utc::now();
    let enabled: Vec<String> = sources(state).into_iter().filter(|s| s.enabled).map(|s| s.id).collect();
    let rows = state.db()?.calendar_events_between(&now.to_rfc3339(), &(now + chrono::Duration::days(days.clamp(1, 14))).to_rfc3339())?;
    let mut seen = std::collections::HashSet::new();
    Ok(rows
        .into_iter()
        .filter(|r| enabled.contains(&r.source_id))
        .filter(|r| seen.insert((r.title.to_lowercase(), r.starts_at.clone())))
        .map(|r| Upcoming {
            id: r.id,
            title: r.title,
            starts_at: r.starts_at,
            ends_at: r.ends_at,
            all_day: r.all_day,
            location: r.location,
            join_url: r.join_url,
            attendees: parse_attendees(&r.attendees),
            calendar: r.calendar,
            source: r.source_id,
            agenda: r.agenda,
        })
        .collect())
}

/// Opens an event's meeting link in the browser (https links only).
pub fn join(state: &AppState, id: &str) -> AppResult<()> {
    let url = state.db()?.calendar_event(id)?.and_then(|e| e.join_url).ok_or_else(|| AppError::msg("This event has no meeting link."))?;
    if !url.starts_with("https://") {
        return Err(AppError::msg("This event's meeting link isn't a secure link."));
    }
    open_in_browser(&url).map_err(AppError::msg)
}

/// The timed event happening now (or starting within 10 minutes), the one
/// that started closest to now when several overlap.
pub fn current(state: &AppState, now: DateTime<Utc>) -> Option<CalendarEvent> {
    let enabled: Vec<String> = sources(state).into_iter().filter(|s| s.enabled).map(|s| s.id).collect();
    if enabled.is_empty() {
        return None;
    }
    let rows = state.db().ok()?.calendar_events_between(&now.to_rfc3339(), &(now + EARLY).to_rfc3339()).ok()?;
    pick_current(rows.into_iter().filter(|r| enabled.contains(&r.source_id)).collect(), now)
}

fn pick_current(rows: Vec<CalendarEvent>, now: DateTime<Utc>) -> Option<CalendarEvent> {
    rows.into_iter()
        .filter(|r| !r.all_day)
        .filter_map(|r| {
            let start = DateTime::parse_from_rfc3339(&r.starts_at).ok()?.with_timezone(&Utc);
            let end = DateTime::parse_from_rfc3339(&r.ends_at).ok()?.with_timezone(&Utc);
            (start - EARLY <= now && now < end).then(|| ((start - now).num_seconds().abs(), r))
        })
        .min_by_key(|(d, _)| *d)
        .map(|(_, r)| r)
}

/// For a new recording: the event it belongs to, when the recording has no
/// title of its own or was started for that event.
pub fn event_for_recording(state: &AppState, title: Option<&str>) -> Option<CalendarEvent> {
    let ev = current(state, Utc::now())?;
    match title.map(str::trim).filter(|t| !t.is_empty()) {
        None => Some(ev),
        Some(t) if t.eq_ignore_ascii_case(&ev.title) => Some(ev),
        Some(_) => None,
    }
}

/// Names for naming speakers: people the call app showed, then the calendar
/// event's attendees; never yourself (by profile name or email), each once.
pub fn attendee_hints(state: &AppState, meeting_id: &str) -> AppResult<Vec<String>> {
    let db = state.db()?;
    let json = db.meeting_calendar_attendees(meeting_id)?;
    // People the call app showed come first: they were really there.
    let shown = db.call_people(meeting_id)?;
    drop(db);
    let me = crate::profile::get(state);
    let mut out: Vec<String> = Vec::new();
    for n in shown.into_iter().chain(hints(&parse_attendees(&json), &me.name, &me.email)) {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(&n)) {
            out.push(n);
        }
    }
    Ok(out)
}

/// Everyone in a meeting (see `MeetingPeople`).
pub fn meeting_people(state: &AppState, meeting_id: &str) -> AppResult<MeetingPeople> {
    let db = state.db()?;
    let invite = db.meeting_invite(meeting_id)?;
    let speakers = db.speakers(meeting_id)?;
    let segments = db.transcript(meeting_id)?;
    let shown = db.call_people(meeting_id)?;
    drop(db);
    let me = crate::profile::get(state);
    let mut lines = std::collections::HashMap::<String, usize>::new();
    for s in &segments {
        if let Some(id) = &s.speaker_id {
            *lines.entry(id.clone()).or_default() += 1;
        }
    }
    let speakers: Vec<(String, String, usize)> = speakers
        .into_iter()
        .map(|s| {
            let n = lines.get(&s.id).copied().unwrap_or(0);
            (s.id, s.display_name.filter(|d| !d.trim().is_empty()).unwrap_or(s.label), n)
        })
        .collect();
    Ok(MeetingPeople {
        event_title: invite.event_title,
        agenda: invite.agenda,
        people: merge_people(&speakers, &shown, &parse_attendees(&invite.attendees), &me.name, &me.email),
    })
}

/// Speakers `(id, name, lines)`, then people the call app showed, then
/// invitees; matched by name (or an invitee's email), each person once.
fn merge_people(speakers: &[(String, String, usize)], shown: &[String], invited: &[Attendee], my_name: &str, my_email: &str) -> Vec<Person> {
    let same = |a: &str, b: &str| !a.trim().is_empty() && a.trim().eq_ignore_ascii_case(b.trim());
    let mut out: Vec<Person> = speakers
        .iter()
        .filter(|(_, _, n)| *n > 0)
        .map(|(id, name, n)| Person { name: name.clone(), speaker_id: Some(id.clone()), lines: *n, ..Default::default() })
        .collect();
    for n in shown {
        match out.iter_mut().find(|p| same(&p.name, n)) {
            Some(p) => p.in_call = true,
            None => out.push(Person { name: n.clone(), in_call: true, ..Default::default() }),
        }
    }
    for a in invited {
        let Some(label) = a.label() else { continue };
        let hit = out.iter_mut().find(|p| same(&p.name, &label) || (p.email.is_some() && p.email == a.email));
        match hit {
            Some(p) => {
                p.invited = true;
                p.organizer |= a.organizer;
                p.email = p.email.take().or(a.email.clone());
            }
            None => out.push(Person { name: label, email: a.email.clone(), invited: true, organizer: a.organizer, ..Default::default() }),
        }
    }
    for p in &mut out {
        p.is_you = same(&p.name, my_name) || (!my_email.is_empty() && p.email.as_deref().is_some_and(|e| e.eq_ignore_ascii_case(my_email)));
    }
    // Who spoke, most first; then the rest as found.
    out.sort_by_key(|p| std::cmp::Reverse(p.lines));
    out
}

/// For a summary made on this computer: the agenda and the names of people
/// who were invited or in the call but aren't already speakers. Background
/// only; owners still have to be said in the transcript.
pub fn summary_context(state: &AppState, meeting_id: &str) -> (Option<String>, Vec<String>) {
    let Ok(p) = meeting_people(state, meeting_id) else { return (None, Vec::new()) };
    let names = p.people.into_iter().filter(|x| x.speaker_id.is_none() && !x.is_you).map(|x| x.name).take(40).collect();
    (p.agenda, names)
}

fn hints(attendees: &[Attendee], my_name: &str, my_email: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for a in attendees {
        if !my_email.is_empty() && a.email.as_deref().is_some_and(|e| e.eq_ignore_ascii_case(my_email)) {
            continue;
        }
        let Some(label) = a.label() else { continue };
        if !my_name.is_empty() && label.eq_ignore_ascii_case(my_name) {
            continue;
        }
        if !out.iter().any(|o| o.eq_ignore_ascii_case(&label)) {
            out.push(label);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guide_opens_only_known_pages() {
        assert!(guide_url("guide").unwrap().starts_with("https://github.com/designvalue/wisp/"));
        assert!(guide_url("google").unwrap().starts_with("https://console.cloud.google.com/"));
        assert!(guide_url("microsoft").unwrap().starts_with("https://entra.microsoft.com/"));
        assert_eq!(guide_url("https://example.com"), None);
    }

    fn row(title: &str, start: &str, end: &str, all_day: bool) -> CalendarEvent {
        CalendarEvent {
            id: title.into(),
            source_id: "s".into(),
            uid: title.into(),
            title: title.into(),
            starts_at: start.into(),
            ends_at: end.into(),
            all_day,
            location: None,
            join_url: None,
            attendees: "[]".into(),
            calendar: String::new(),
            agenda: None,
        }
    }

    #[test]
    fn current_event_is_the_one_starting_closest() {
        let now = DateTime::parse_from_rfc3339("2026-12-18T10:02:00Z").unwrap().with_timezone(&Utc);
        let rows = vec![
            row("Holiday", "2026-12-18T00:00:00Z", "2026-12-19T00:00:00Z", true),
            row("Long workshop", "2026-12-18T08:00:00Z", "2026-12-18T12:00:00Z", false),
            row("Standup", "2026-12-18T10:00:00Z", "2026-12-18T10:15:00Z", false),
            row("Next", "2026-12-18T10:30:00Z", "2026-12-18T11:00:00Z", false),
        ];
        assert_eq!(pick_current(rows.clone(), now).unwrap().title, "Standup");
        // Ten minutes early counts.
        let early = DateTime::parse_from_rfc3339("2026-12-18T10:21:00Z").unwrap().with_timezone(&Utc);
        assert_eq!(pick_current(rows.clone(), early).unwrap().title, "Next");
        let late = DateTime::parse_from_rfc3339("2026-12-18T13:00:00Z").unwrap().with_timezone(&Utc);
        assert!(pick_current(rows, late).is_none(), "all-day events never title a recording");
    }

    #[test]
    fn app_registrations_are_checked() {
        assert!(check_app("google", "123-abc.apps.googleusercontent.com", Some("GOCSPX-x_y")).is_ok());
        assert!(check_app("google", "123-abc", None).is_err());
        assert!(check_app("google", "a b.apps.googleusercontent.com", None).is_err());
        assert!(check_app("google", "123.apps.googleusercontent.com", Some("has space")).is_err());
        assert!(check_app("microsoft", "1a2b3c4d-1111-2222-3333-444455556666", None).is_ok());
        assert!(check_app("microsoft", "not-a-guid", None).is_err());
        assert!(check_app("other", "x", None).is_err());
    }

    #[test]
    fn hints_leave_you_out_and_never_repeat() {
        let a = |n: Option<&str>, e: Option<&str>| Attendee { name: n.map(Into::into), email: e.map(Into::into), organizer: false };
        let list = [a(Some("Srinivasan"), Some("me@x.com")), a(Some("Priya Raman"), Some("priya@x.com")), a(None, Some("arun@x.com")), a(Some("priya raman"), None), a(Some("Me Again"), Some("ME@x.com"))];
        assert_eq!(hints(&list, "Srinivasan", "me@x.com"), ["Priya Raman", "arun"]);
    }

    #[test]
    fn people_merge_speakers_the_call_and_the_invite() {
        let speakers = vec![("s1".to_string(), "Priya".to_string(), 12), ("s2".to_string(), "Speaker 2".to_string(), 3), ("s3".to_string(), "Speaker 3".to_string(), 0)];
        let shown = vec!["priya".to_string(), "Arun K".to_string()];
        let invited = vec![
            Attendee { name: Some("Arun K".into()), email: Some("arun@x.com".into()), organizer: true },
            Attendee { name: Some("Maya".into()), email: Some("maya@x.com".into()), organizer: false },
            Attendee { name: Some("Priya".into()), email: Some("priya@x.com".into()), organizer: false },
        ];
        let p = merge_people(&speakers, &shown, &invited, "Maya", "");
        let names: Vec<&str> = p.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["Priya", "Speaker 2", "Arun K", "Maya"], "silent speakers are left out");
        assert!(p[0].in_call && p[0].invited && p[0].email.as_deref() == Some("priya@x.com"));
        assert!(p[2].organizer && p[2].in_call && p[2].speaker_id.is_none());
        assert!(p[3].is_you && !p[0].is_you);
    }
}
