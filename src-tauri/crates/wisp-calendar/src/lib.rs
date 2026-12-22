//! Calendar events for Wisp (PRD FR-18.01, FR-04.09): read-only, from
//!
//! - an ICS link (`ics`), e.g. Google's "secret address in iCal format" or an
//!   Outlook published calendar;
//! - Google Calendar (`google`) and Microsoft 365 / Outlook.com (`microsoft`)
//!   after the user signs in (OAuth with PKCE on a loopback address);
//! - the macOS calendar store (`macos`), which already holds the Google,
//!   Exchange and iCloud accounts added to the Calendar app.
//!
//! Only what Wisp uses is kept: title, times, location, a join link,
//! attendee names and emails (and who organised it), the calendar's name,
//! and the agenda: the description as plain text, without the call app's
//! joining block (links, meeting ID, passcode, dial-in numbers).

pub mod google;
pub mod ics;
pub mod microsoft;
pub mod oauth;
#[cfg(target_os = "macos")]
pub mod macos;

use std::sync::OnceLock;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, thiserror::Error)]
pub enum CalendarError {
    #[error("{0}")]
    Http(String),
    #[error("{0}")]
    Parse(String),
    #[error("Sign-in expired. Connect the calendar again.")]
    Unauthorized,
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, CalendarError>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Attendee {
    pub name: Option<String>,
    pub email: Option<String>,
    /// The person who sent the invite.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub organizer: bool,
}

impl Attendee {
    /// A display name: the name, else the part of the email before "@".
    pub fn label(&self) -> Option<String> {
        self.name
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty() && !n.contains('@'))
            .map(str::to_string)
            .or_else(|| self.email.as_deref().and_then(|e| e.split('@').next()).filter(|s| !s.is_empty()).map(str::to_string))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    /// Stable within its source for this occurrence (uid plus start).
    pub uid: String,
    pub title: String,
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
    pub all_day: bool,
    pub location: Option<String>,
    pub join_url: Option<String>,
    pub attendees: Vec<Attendee>,
    pub calendar: String,
    /// The invite's description as plain text, without the joining block.
    pub agenda: Option<String>,
}

/// Longest agenda kept, in characters.
pub const AGENDA_MAX: usize = 4000;

/// An invite's description as an agenda: plain text (HTML tags removed),
/// without the call app's joining block, blank runs collapsed, capped.
/// `None` when nothing is left. Untrusted text: shown, never acted on.
pub fn agenda(description: &str) -> Option<String> {
    let text = if description.contains('<') && description.contains('>') { html_text(description) } else { description.to_string() };
    let mut lines: Vec<String> = Vec::new();
    for raw in text.replace("\r\n", "\n").replace('\r', "\n").lines() {
        let line: String = raw.chars().filter(|c| !c.is_control()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
        if is_joining_block(&line) {
            break;
        }
        if line.is_empty() && lines.last().is_none_or(|l| l.is_empty()) {
            continue;
        }
        lines.push(line);
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    let out: String = lines.join("\n").chars().take(AGENDA_MAX).collect();
    (!out.trim().is_empty()).then_some(out)
}

/// Where Teams, Zoom, Meet and Webex start the part of an invite that is
/// only about joining (links, IDs, passcodes, phone numbers).
fn is_joining_block(line: &str) -> bool {
    let l = line.to_lowercase();
    (line.len() >= 10 && line.chars().all(|c| c == '_' || c == '-' || c == '─' || c == '=') && line.chars().filter(|c| *c == '_').count() >= 10)
        || l.starts_with("microsoft teams meeting")
        || l.starts_with("microsoft teams need help")
        || l.starts_with("join zoom meeting")
        || l.starts_with("join with google meet")
        || l.starts_with("join on your computer")
        || l.starts_with("join the meeting now")
        || l.starts_with("-::~:~::")
        || l.contains("is inviting you to a scheduled zoom meeting")
}

/// Rough plain text from the HTML a calendar sometimes sends: line breaks
/// for block tags, other tags dropped, the common entities decoded.
fn html_text(html: &str) -> String {
    static TAG: OnceLock<regex::Regex> = OnceLock::new();
    static BREAK: OnceLock<regex::Regex> = OnceLock::new();
    let brk = BREAK.get_or_init(|| regex::Regex::new(r"(?i)<\s*(br|/p|/div|/h[1-6]|/tr)\b[^>]*>|<\s*li\b[^>]*>").expect("break pattern"));
    let tag = TAG.get_or_init(|| regex::Regex::new(r"(?s)<[^>]*>").expect("tag pattern"));
    let text = brk.replace_all(html, |c: &regex::Captures| if c[0].to_lowercase().contains("<li") { "\n- ".to_string() } else { "\n".to_string() });
    tag.replace_all(&text, "")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

/// Marks the organizer and adds them (or merges them, by email) into a
/// list of invitees; rooms and nameless entries are left out, 100 at most.
pub fn people(organizer: Option<Attendee>, invited: impl IntoIterator<Item = Attendee>) -> Vec<Attendee> {
    let mut out: Vec<Attendee> = Vec::new();
    for (is_org, mut a) in organizer.into_iter().map(|a| (true, a)).chain(invited.into_iter().map(|a| (false, a))) {
        a.organizer = is_org;
        if a.label().is_none() {
            continue;
        }
        if let Some(o) = out.iter_mut().find(|o| o.email.is_some() && o.email == a.email) {
            if o.name.is_none() {
                o.name = a.name;
            }
            continue;
        }
        out.push(a);
    }
    out.truncate(100);
    out
}

/// Text from a calendar is untrusted: one line, no control characters, capped.
pub fn clean(s: &str, max: usize) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(max).collect()
}

/// The first video-call link in some text (location, description, notes).
pub fn find_join_url(text: &str) -> Option<String> {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(
            r#"https://(?:[\w-]+\.)?(?:zoom\.us/(?:j|my|w)/[^\s<>"']+|meet\.google\.com/[a-z]{3}-[a-z]{4}-[a-z]{3}[^\s<>"']*|teams\.microsoft\.com/l/meetup-join/[^\s<>"']+|teams\.live\.com/meet/[^\s<>"']+|[\w-]+\.webex\.com/[^\s<>"']+|whereby\.com/[^\s<>"']+|meet\.jit\.si/[^\s<>"']+)"#,
        )
        .expect("join link pattern")
    });
    re.find(text).map(|m| m.as_str().trim_end_matches(['.', ',', ')', ']', '>']).to_string())
}

/// Sorts by start and drops events outside `[from, to)` and duplicates.
pub fn tidy(mut events: Vec<Event>, from: DateTime<Utc>, to: DateTime<Utc>) -> Vec<Event> {
    events.retain(|e| e.end > from && e.start < to && e.end >= e.start);
    events.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| a.title.cmp(&b.title)));
    let mut seen = std::collections::HashSet::new();
    events.retain(|e| seen.insert((e.uid.clone(), e.start)));
    events
}

/// A small HTTP agent with timeouts, shared by the online sources.
pub(crate) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(30)))
        .http_status_as_error(false)
        .user_agent(concat!("Wisp/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

pub(crate) fn http_err(e: impl std::fmt::Display) -> CalendarError {
    CalendarError::Http(format!("Couldn't reach the calendar: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_meeting_links() {
        assert_eq!(find_join_url("Join: https://us02web.zoom.us/j/123456?pwd=abc."), Some("https://us02web.zoom.us/j/123456?pwd=abc".into()));
        assert_eq!(find_join_url("meet https://meet.google.com/abc-defg-hij now"), Some("https://meet.google.com/abc-defg-hij".into()));
        assert!(find_join_url("<https://teams.microsoft.com/l/meetup-join/19%3ameeting_x/0?context=%7b%7d>").unwrap().starts_with("https://teams.microsoft.com/l/meetup-join/"));
        assert_eq!(find_join_url("Room 4B"), None);
        assert_eq!(find_join_url("https://evil.example/zoom.us/j/1"), None);
    }

    #[test]
    fn attendee_labels_never_invent() {
        assert_eq!(Attendee { name: Some("Priya Raman".into()), ..Default::default() }.label().as_deref(), Some("Priya Raman"));
        assert_eq!(Attendee { name: Some("arun@x.com".into()), email: Some("arun@x.com".into()), ..Default::default() }.label().as_deref(), Some("arun"));
        assert_eq!(Attendee::default().label(), None);
    }

    #[test]
    fn agenda_keeps_the_text_and_drops_the_joining_block() {
        let teams = "Agenda:\r\n1. Launch date\r\n2. Pricing page\r\n\r\n\r\n\r\nNotes from Arun\r\n________________________________________________________________________________\r\nMicrosoft Teams meeting\r\nJoin on your computer, mobile app or room device\r\nClick here to join the meeting\r\nMeeting ID: 123 456 789\r\nPasscode: abc123";
        assert_eq!(agenda(teams).as_deref(), Some("Agenda:\n1. Launch date\n2. Pricing page\n\nNotes from Arun"));
        assert_eq!(agenda("Join Zoom Meeting\nhttps://zoom.us/j/1\nPasscode: 9"), None);
        assert_eq!(agenda("  \n \n"), None);
        let html = "<p>Review the <b>Q1</b> plan</p><ul><li>Budget &amp; hiring</li><li>Risks</li></ul>";
        assert_eq!(agenda(html).as_deref(), Some("Review the Q1 plan\n\n- Budget & hiring\n- Risks"));
        assert_eq!(agenda(&"x".repeat(9000)).map(|a| a.len()), Some(AGENDA_MAX));
    }

    #[test]
    fn the_organizer_is_marked_once() {
        let a = |n: &str, e: &str| Attendee { name: Some(n.into()), email: Some(e.into()), organizer: false };
        let p = people(Some(a("Arun", "arun@x.com")), vec![a("Arun K", "arun@x.com"), a("Priya", "priya@x.com"), Attendee::default()]);
        assert_eq!(p.len(), 2);
        assert!(p[0].organizer && p[0].name.as_deref() == Some("Arun"));
        assert!(!p[1].organizer);
    }
}
