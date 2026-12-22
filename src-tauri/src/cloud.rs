//! Optional cloud AI (PRD §27, final build): the user's own API keys, which
//! task runs where, and approval before a meeting's text leaves the device.
//!
//! Rules:
//! - Off until the user turns on external connections and routes a task to a
//!   provider. Wisp AI on this computer stays the default.
//! - Only text is sent (transcript lines, speaker names, the title, summary
//!   items or retrieved excerpts), never audio.
//! - Before the first send of a meeting to a provider, the user sees what goes
//!   where and approves it. Jobs without approval do not send anything.
//! - Keys live in the system keychain, never in the database or logs.
//! - Every send is written to the privacy log (what kind, where, how many
//!   tokens), never the content.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use wisp_cloud::{CloudBackend, Kind, ProviderConfig, Redactor};
use wisp_llm::client::EngineProcess;
use wisp_llm::harness::{Backend, Generated, Output};
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

const SETTINGS_KEY: &str = "cloud.settings";
const CONSENT_PREFIX: &str = "cloud.consent.";
const KEYCHAIN_SERVICE: &str = "org.wisp.desktop";
/// Errors that start with this are shown as the approval dialog, not as a failure.
pub const NEEDS_APPROVAL: &str = "needs-approval:";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Task {
    Summary,
    Translate,
    Ask,
    Memory,
}

impl Task {
    fn label(self) -> &'static str {
        match self {
            Task::Summary => "summary",
            Task::Translate => "translation",
            Task::Ask => "Ask AI",
            Task::Memory => "suggestions of what Wisp should know",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Routes {
    pub summary: String,
    pub translate: String,
    pub ask: String,
    pub memory: String,
}

impl Default for Routes {
    fn default() -> Self {
        let local = || "local".to_string();
        Routes { summary: local(), translate: local(), ask: local(), memory: local() }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Redaction {
    pub emails: bool,
    pub phones: bool,
    pub names: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct CloudSettings {
    /// The master switch: "Allow external connections". Off by default.
    pub enabled: bool,
    pub providers: Vec<ProviderConfig>,
    pub routes: Routes,
    pub redact: Redaction,
}

impl Default for CloudSettings {
    fn default() -> Self {
        let p = |id: &str, kind| ProviderConfig { id: id.into(), kind, model: String::new(), base_url: String::new(), price_in: None, price_out: None };
        CloudSettings {
            enabled: false,
            providers: vec![p("anthropic", Kind::Anthropic), p("openai", Kind::OpenAi), p("gemini", Kind::Gemini), p("compatible", Kind::Compatible), p("chatgpt", Kind::ChatGpt)],
            routes: Routes::default(),
            redact: Redaction::default(),
        }
    }
}

impl CloudSettings {
    pub fn provider(&self, id: &str) -> Option<&ProviderConfig> {
        self.providers.iter().find(|p| p.id == id)
    }

    fn route(&self, task: Task) -> &str {
        match task {
            Task::Summary => &self.routes.summary,
            Task::Translate => &self.routes.translate,
            Task::Ask => &self.routes.ask,
            Task::Memory => &self.routes.memory,
        }
    }
}

pub fn settings(state: &AppState) -> CloudSettings {
    let stored = state.db().ok().and_then(|db| db.get_setting(SETTINGS_KEY).ok().flatten());
    let mut s: CloudSettings = stored.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
    // Keep the four providers, in order, whatever was stored.
    let defaults = CloudSettings::default();
    s.providers = defaults
        .providers
        .into_iter()
        .map(|d| s.providers.iter().find(|p| p.id == d.id).cloned().map(|p| ProviderConfig { kind: d.kind, ..p }).unwrap_or(d))
        .collect();
    s
}

pub fn save_settings(state: &AppState, mut new: CloudSettings) -> AppResult<CloudSettings> {
    let defaults = CloudSettings::default();
    new.providers.retain(|p| defaults.provider(&p.id).is_some_and(|d| d.kind == p.kind));
    for p in &new.providers {
        if p.kind == Kind::Compatible && !p.base_url.trim().is_empty() {
            p.check_base_url().map_err(AppError::msg)?;
        }
        for price in [p.price_in, p.price_out].into_iter().flatten() {
            if !(0.0..=10_000.0).contains(&price) {
                return Err(AppError::msg("Enter prices in US$ per million tokens"));
            }
        }
    }
    for route in [&new.routes.summary, &new.routes.translate, &new.routes.ask, &new.routes.memory] {
        if route != "local" && defaults.provider(route).is_none() {
            return Err(AppError::msg(format!("Unknown provider: {route}")));
        }
    }
    // Read the old settings first: `settings` takes the database lock itself,
    // and taking it twice on one thread hangs Wisp for good.
    let old = settings(state);
    let db = state.db()?;
    db.set_setting(SETTINGS_KEY, &serde_json::to_value(&new).map_err(|e| AppError::msg(e.to_string()))?)?;
    if old.enabled != new.enabled {
        let detail = if new.enabled { "External connections turned on (each meeting still needs your approval before it is sent)" } else { "External connections turned off" };
        db.log_privacy_event("cloud_setting", None, Some(detail))?;
    }
    drop(db);
    Ok(settings(state))
}

// ---- keys -------------------------------------------------------------------------------

fn key_entry(id: &str) -> AppResult<keyring::Entry> {
    keyring::Entry::new(KEYCHAIN_SERVICE, &format!("provider:{id}")).map_err(|e| AppError::msg(e.to_string()))
}

pub fn has_key(id: &str) -> bool {
    if id == crate::chatgpt::PROVIDER_ID {
        return crate::chatgpt::signed_in();
    }
    key_entry(id).ok().and_then(|e| e.get_password().ok()).is_some_and(|k| !k.is_empty())
}

/// The provider's key, or for ChatGPT a current access token.
fn load_key(state: &AppState, id: &str) -> AppResult<Zeroizing<String>> {
    if id == crate::chatgpt::PROVIDER_ID {
        return crate::chatgpt::access_token(state);
    }
    Ok(Zeroizing::new(key_entry(id).ok().and_then(|e| e.get_password().ok()).unwrap_or_default()))
}

pub fn set_key(state: &AppState, id: &str, key: &str) -> AppResult<()> {
    if CloudSettings::default().provider(id).is_none() {
        return Err(AppError::msg("Unknown provider"));
    }
    if id == crate::chatgpt::PROVIDER_ID {
        return Err(AppError::msg("Use “Continue with ChatGPT” instead of a key"));
    }
    let entry = key_entry(id)?;
    let key = key.trim();
    let db = state.db()?;
    if key.is_empty() {
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => {}
            Err(e) => return Err(AppError::msg(format!("Could not remove the key: {e}"))),
        }
        db.log_privacy_event("cloud_key", None, Some(&format!("API key for {id} removed")))?;
    } else {
        if key.len() > 4096 || key.chars().any(char::is_whitespace) {
            return Err(AppError::msg("That doesn't look like an API key"));
        }
        entry.set_password(key).map_err(|e| AppError::msg(format!("Could not save the key in the keychain: {e}")))?;
        db.log_privacy_event("cloud_key", None, Some(&format!("API key for {id} saved in the system keychain")))?;
    }
    Ok(())
}

// ---- approval ---------------------------------------------------------------------------

fn approvals(state: &AppState, meeting_id: &str) -> Vec<String> {
    state
        .db()
        .ok()
        .and_then(|db| db.get_setting(&format!("{CONSENT_PREFIX}{meeting_id}")).ok().flatten())
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

/// Where the text would actually go: a compatible server's address or the
/// ChatGPT account, so changing either asks again.
fn destination(p: &ProviderConfig) -> String {
    match p.kind {
        Kind::Compatible => p.base_url(),
        Kind::ChatGpt => crate::chatgpt::account().unwrap_or_default(),
        _ => String::new(),
    }
}

/// Ask AI sends short excerpts; the other tasks send the whole transcript.
fn scope(task: Task) -> &'static str {
    if task == Task::Ask { "excerpts" } else { "full" }
}

fn approval_key(p: &ProviderConfig, scope: &str) -> String {
    format!("{}|{}|{}", p.id, destination(p), scope)
}

/// An approval to send the whole transcript also covers excerpts.
pub fn approved(state: &AppState, meeting_id: &str, provider: &ProviderConfig, task: Task) -> bool {
    let list = approvals(state, meeting_id);
    let full = approval_key(provider, "full");
    let wanted = approval_key(provider, scope(task));
    list.iter().any(|k| *k == full || *k == wanted)
}

pub fn approve(state: &AppState, meeting_ids: &[String], provider: &str, task: Task) -> AppResult<()> {
    let s = settings(state);
    let p = s.provider(provider).ok_or_else(|| AppError::msg("Unknown provider"))?;
    let key = approval_key(p, scope(task));
    for id in meeting_ids {
        let mut list = approvals(state, id);
        if !list.contains(&key) {
            list.push(key.clone());
            let db = state.db()?;
            db.set_setting(&format!("{CONSENT_PREFIX}{id}"), &serde_json::json!(list))?;
            db.log_privacy_event(
                "cloud_approved",
                Some(id),
                Some(&format!(
                    "You approved sending this meeting's {} to {} ({})",
                    if task == Task::Ask { "excerpts for Ask AI" } else { "text" },
                    p.kind.label(),
                    p.model()
                )),
            )?;
        }
    }
    Ok(())
}

pub fn forget_approvals(state: &AppState) -> AppResult<usize> {
    let db = state.db()?;
    let n = db.delete_settings_with_prefix(CONSENT_PREFIX)?;
    db.log_privacy_event("cloud_approvals_cleared", None, Some(&format!("{n} meeting approval(s) forgotten; Wisp will ask again")))?;
    Ok(n)
}

/// What the approval dialog needs to know (sent inside the error text).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalRequest {
    pub task: Task,
    pub provider: String,
    pub meeting_ids: Vec<String>,
}

fn needs_approval(task: Task, provider: &str, meeting_ids: Vec<String>) -> AppError {
    let req = ApprovalRequest { task, provider: provider.into(), meeting_ids };
    AppError::msg(format!("{NEEDS_APPROVAL}{}", serde_json::to_string(&req).unwrap_or_default()))
}

/// Where a task runs: `None` for this computer, or the provider to use.
/// `choice` is a per-meeting override ("local" or a provider id).
pub fn provider_for(state: &AppState, task: Task, choice: Option<&str>) -> Option<ProviderConfig> {
    let s = settings(state);
    if !s.enabled {
        return None;
    }
    let route = choice.filter(|c| !c.is_empty()).unwrap_or(s.route(task));
    if route == "local" {
        return None;
    }
    s.provider(route).cloned()
}

/// Fails with [`NEEDS_APPROVAL`] when one of the meetings is not approved
/// for this provider.
pub fn check_approved(state: &AppState, task: Task, provider: &ProviderConfig, meeting_ids: &[String]) -> AppResult<()> {
    let missing: Vec<String> = meeting_ids.iter().filter(|id| !approved(state, id, provider, task)).cloned().collect();
    if missing.is_empty() { Ok(()) } else { Err(needs_approval(task, &provider.id, missing)) }
}

/// A ready backend for `provider`, after checking approval for every meeting.
pub fn backend(state: &AppState, task: Task, provider: &ProviderConfig, meeting_ids: &[String]) -> AppResult<CloudBackend> {
    check_approved(state, task, provider, meeting_ids)?;
    let s = settings(state);
    let mut names = Vec::new();
    if s.redact.names {
        let db = state.db()?;
        for id in meeting_ids {
            for sp in db.speakers(id)? {
                names.extend(sp.display_name.filter(|n| !n.trim().is_empty()));
            }
        }
    }
    let redactor = Redactor::new(s.redact.emails, s.redact.phones, names);
    CloudBackend::new(provider.clone(), load_key(state, &provider.id)?, redactor).map_err(AppError::msg)
}

/// Writes what was sent (never the content) to the privacy log.
pub fn log_sent(state: &AppState, task: Task, meeting_id: Option<&str>, backend: &CloudBackend, extra: &str) {
    let c = backend.config();
    let u = backend.usage;
    let detail = format!(
        "{} sent to {} ({}): {} request(s), about {} tokens of text sent and {} received{}; no audio",
        task.label(),
        c.kind.label(),
        c.model(),
        u.requests,
        u.input_tokens,
        u.output_tokens,
        if extra.is_empty() { String::new() } else { format!("; {extra}") }
    );
    if let Ok(db) = state.db() {
        let _ = db.log_privacy_event("cloud_sent", meeting_id, Some(&detail));
    }
}

/// The local engine or a cloud provider, behind one `Backend`.
pub enum Engine {
    Local(EngineProcess),
    Cloud(Box<CloudBackend>),
}

impl Backend for Engine {
    fn count_tokens(&mut self, texts: &[String]) -> Result<Vec<u32>, String> {
        match self {
            Engine::Local(p) => p.count_tokens(texts),
            Engine::Cloud(c) => c.count_tokens(texts),
        }
    }

    fn generate(
        &mut self,
        system: &str,
        user: &str,
        output: &Output,
        max_tokens: u32,
        temperature: f32,
        seed: u32,
        progress: &mut dyn FnMut(u32, u32),
    ) -> Result<Generated, String> {
        match self {
            Engine::Local(p) => p.generate(system, user, output, max_tokens, temperature, seed, progress),
            Engine::Cloud(c) => c.generate(system, user, output, max_tokens, temperature, seed, progress),
        }
    }
}

/// Context size used to plan cloud work: whole meetings fit in one part.
pub const CLOUD_CTX: u32 = 120_000;

// ---- preview ----------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewMeeting {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub task: Task,
    pub provider: String,
    pub provider_label: String,
    pub model: String,
    pub meetings: Vec<PreviewMeeting>,
    /// Plain descriptions of what is sent.
    pub sends: Vec<String>,
    pub redaction: Redaction,
    /// Rough count of tokens sent.
    pub tokens: u32,
    /// US$, when a price is known: (text sent, longest possible answer).
    pub cost_in: Option<f64>,
    pub cost_out_max: Option<f64>,
    pub has_key: bool,
}

/// Published per-million-token prices for Claude models (US$), checked
/// 2026-11-03. Other providers' prices are entered by the user.
fn known_price(model: &str) -> Option<(f64, f64)> {
    match model {
        "claude-opus-5-5" => Some((4.0, 20.0)),
        "claude-sonnet-5-5" => Some((2.0, 10.0)),
        "claude-haiku-5-5" => Some((0.10, 0.50)),
        "claude-fable-5-2" => Some((8.0, 40.0)),
        _ => None,
    }
}

pub fn preview(app: &AppHandle, task: Task, provider_id: &str, meeting_ids: &[String]) -> AppResult<Preview> {
    let state = app.state::<AppState>();
    let s = settings(&state);
    let p = s.provider(provider_id).ok_or_else(|| AppError::msg("Unknown provider"))?.clone();
    let mut meetings = Vec::new();
    let mut chars = String::new();
    {
        let db = state.db()?;
        for id in meeting_ids {
            let m = db.get_meeting(id)?;
            meetings.push(PreviewMeeting { id: id.clone(), title: m.title.clone() });
            if task != Task::Ask {
                for seg in db.transcript(id)? {
                    chars.push_str(&seg.text);
                    chars.push_str("\n S000 Speaker 1: ");
                }
            }
        }
    }
    let sends: Vec<String> = match task {
        Task::Summary => vec!["The transcript text, with speaker names and line numbers".into(), "The meeting title".into(), "Wisp's instructions for the summary".into()],
        Task::Translate => vec!["The transcript text (each line once)".into(), "The summary, decisions and action items".into(), "Wisp's translation instructions".into()],
        Task::Memory => vec!["The transcript text, with speaker names and line numbers".into(), "Wisp's instructions for suggesting what it should know".into()],
        Task::Ask => vec!["Your question".into(), "Short excerpts from these meetings that match it (transcript, summary, decisions, actions)".into(), "Wisp's instructions for answering with sources".into()],
    };
    let mut tokens = wisp_cloud::backend::estimate_tokens(&chars) + 1_500;
    if task == Task::Ask {
        tokens = 4_000;
    }
    if task == Task::Translate {
        tokens = tokens * 2 + 1_000;
    }
    let price = match (p.price_in, p.price_out) {
        (Some(i), Some(o)) => Some((i, o)),
        _ => known_price(&p.model()),
    };
    let out_max = wisp_cloud::provider::output_budget(3_000) as f64;
    Ok(Preview {
        task,
        provider: p.id.clone(),
        provider_label: p.kind.label().into(),
        model: p.model(),
        meetings,
        sends,
        redaction: s.redact.clone(),
        tokens,
        cost_in: price.map(|(i, _)| tokens as f64 * i / 1_000_000.0),
        cost_out_max: price.map(|(_, o)| out_max * o / 1_000_000.0),
        has_key: p.kind == Kind::Compatible || has_key(&p.id),
    })
}

/// Checks a provider's key (and address) by listing its models.
pub fn test(state: &AppState, provider_id: &str) -> AppResult<Vec<String>> {
    let s = settings(state);
    let p = s.provider(provider_id).ok_or_else(|| AppError::msg("Unknown provider"))?.clone();
    let probe = ProviderConfig { model: if p.model().is_empty() { "probe".into() } else { p.model() }, ..p };
    let backend = CloudBackend::new(probe, load_key(state, provider_id)?, Redactor::default()).map_err(AppError::msg)?;
    let models = backend.list_models().map_err(AppError::msg)?;
    if let Ok(db) = state.db() {
        let _ = db.log_privacy_event("cloud_test", None, Some(&format!("Checked the connection to {} (no meeting data sent)", backend.config().kind.label())));
    }
    Ok(models)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_settings_returns_instead_of_hanging() {
        let state = AppState::new(std::env::temp_dir(), wisp_storage::Db::open_in_memory().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let on = CloudSettings { enabled: true, ..Default::default() };
            let saved = save_settings(&state, on).map(|s| s.enabled);
            let _ = tx.send(saved);
        });
        let saved = rx.recv_timeout(std::time::Duration::from_secs(10)).expect("saving the settings hung");
        assert!(saved.unwrap(), "turned on");
    }

    #[test]
    fn approvals_follow_the_destination_and_scope() {
        let mut p = CloudSettings::default().provider("compatible").unwrap().clone();
        p.base_url = "http://localhost:11434/v1".into();
        let local = approval_key(&p, scope(Task::Summary));
        p.base_url = "https://remote.example/v1".into();
        assert_ne!(local, approval_key(&p, scope(Task::Summary)), "a new address asks again");
        assert_ne!(approval_key(&p, scope(Task::Ask)), approval_key(&p, scope(Task::Memory)), "excerpts don't cover the whole transcript");
        assert_eq!(scope(Task::Translate), "full");
    }

    #[test]
    fn off_by_default_and_local_first() {
        let s = CloudSettings::default();
        assert!(!s.enabled);
        assert_eq!(s.routes, Routes::default());
        assert_eq!(s.route(Task::Summary), "local");
        assert_eq!(s.providers.len(), 5);
        assert_eq!(s.redact, Redaction::default());
    }

    #[test]
    fn approval_errors_carry_what_the_dialog_needs() {
        let e = needs_approval(Task::Ask, "anthropic", vec!["m1".into()]).to_string();
        let json = e.strip_prefix(NEEDS_APPROVAL).unwrap();
        let req: ApprovalRequest = serde_json::from_str(json).unwrap();
        assert_eq!(req.provider, "anthropic");
        assert_eq!(req.meeting_ids, vec!["m1".to_string()]);
    }

    #[test]
    fn claude_prices_are_known_others_entered() {
        assert_eq!(known_price("claude-opus-5-5"), Some((4.0, 20.0)));
        assert_eq!(known_price("gpt-anything"), None);
    }
}
