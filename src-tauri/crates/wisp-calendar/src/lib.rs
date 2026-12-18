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
//! attendee names and emails, and the calendar's name. Event descriptions
//! are read only to find a join link and never stored.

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
        assert_eq!(Attendee { name: Some("Priya Raman".into()), email: None }.label().as_deref(), Some("Priya Raman"));
        assert_eq!(Attendee { name: Some("arun@x.com".into()), email: Some("arun@x.com".into()) }.label().as_deref(), Some("arun"));
        assert_eq!(Attendee::default().label(), None);
    }
}
