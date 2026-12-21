//! Names from the call app. While recording, Wisp notes who Teams, Zoom or
//! another call app shows in the call and when it shows someone talking
//! (the labels it gives a screen reader, such as "Priya Raman, Unmuted,
//! Speaking"). After transcription those moments name the call's speakers
//! (see `wisp_storage::callnames`), only where they clearly line up.
//! Chat messages and anything else in the app are never read or kept.

// Reading the call app is macOS-only for now; elsewhere these helpers are
// only exercised by the tests.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::time::Duration;

use tauri::{AppHandle, Manager};
use wisp_storage::callnames::Talking;

use crate::state::AppState;

/// Name speakers from the call app (default on; needs Accessibility on macOS).
pub const SETTING_CALL_NAMES: &str = "transcripts.callNames";

const SAMPLE: Duration = Duration::from_millis(500);
/// A "talking" mark that disappears for less than this is the same turn.
const GAP_MS: i64 = 1_200;

/// Words a call app puts next to a person's name.
const STATUS: &[&str] = &[
    "muted", "unmuted", "mic on", "mic off", "microphone", "speaking", "talking", "video", "camera", "presenting",
    "presenter", "organizer", "organiser", "attendee", "guest", "external", "host", "co-host", "cohost", "hand raised",
    "raised hand", "in the lobby", "computer audio", "audio", "on hold", "pinned", "spotlighted", "active speaker",
];

/// Words that are a control, not a person.
const CONTROLS: &[&str] = &[
    "mute", "unmute", "camera", "video", "share", "leave", "chat", "people", "participants", "more", "raise", "react",
    "view", "audio", "microphone", "settings", "record", "captions", "end", "reactions", "apps", "notes", "rooms",
];

/// A person the call app shows, and whether it shows them talking.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    pub name: String,
    pub talking: bool,
}

fn is_status(token: &str) -> bool {
    let t = token.trim().to_lowercase();
    !t.is_empty() && STATUS.iter().any(|s| t.contains(s))
}

fn says_talking(token: &str) -> bool {
    let t = token.to_lowercase();
    (t.contains("speaking") || t.contains("talking") || t.contains("active speaker"))
        && !t.contains("not speaking")
        && !t.contains("not talking")
}

/// Cleans a shown name; `None` for you ("(You)") or anything that isn't a name.
fn clean_name(raw: &str) -> Option<String> {
    let mut name = raw.trim().to_string();
    while let Some(open) = name.rfind('(') {
        let tag = name[open..].to_lowercase();
        if tag.contains("you") || tag.contains("me)") {
            return None;
        }
        name = name[..open].trim_end().to_string();
    }
    let name = name.trim().trim_matches(|c: char| c == '-' || c == '·').trim().to_string();
    let lower = name.to_lowercase();
    let words = name.split_whitespace().count();
    let ok = (1..=60).contains(&name.chars().count())
        && name.chars().any(char::is_alphabetic)
        && words <= 6
        && !name.contains(':')
        && !name.contains('/')
        && lower != "you"
        && lower != "me"
        && !CONTROLS.contains(&lower.as_str())
        && !is_status(&lower);
    ok.then_some(name)
}

/// Reads a participant label, e.g. "Priya Raman, Unmuted, Speaking",
/// "Arun (Guest), Video off", "Priya is speaking", "Speaking: Priya".
pub fn parse(label: &str) -> Option<Seen> {
    let label = label.trim();
    if label.is_empty() || label.chars().count() > 160 {
        return None;
    }
    let lower = label.to_lowercase();
    for suffix in [" is speaking", " is talking"] {
        if let Some(name) = lower.strip_suffix(suffix).map(|n| &label[..n.len()]) {
            return clean_name(name).map(|name| Seen { name, talking: true });
        }
    }
    for prefix in ["speaking:", "talking:", "active speaker:"] {
        if lower.starts_with(prefix) {
            return clean_name(&label[prefix.len()..]).map(|name| Seen { name, talking: true });
        }
    }
    let mut parts = label.split([',', ';']).map(str::trim).filter(|p| !p.is_empty());
    let first = parts.next()?;
    let rest: Vec<&str> = parts.collect();
    // A person's label carries at least one status, and nothing but statuses.
    if rest.is_empty() || !rest.iter().all(|p| is_status(p)) {
        return None;
    }
    let name = clean_name(first)?;
    Some(Seen { name, talking: rest.iter().any(|p| says_talking(p)) })
}

/// Collects who was shown and when they were shown talking.
pub struct Timeline {
    me: String,
    people: Vec<String>,
    open: Vec<(String, i64, i64)>,
    done: Vec<Talking>,
}

impl Timeline {
    pub fn new(my_name: &str) -> Self {
        Timeline { me: my_name.trim().to_lowercase(), people: Vec::new(), open: Vec::new(), done: Vec::new() }
    }

    fn is_me(&self, name: &str) -> bool {
        let n = name.to_lowercase();
        !self.me.is_empty() && (n == self.me || n.starts_with(&format!("{} ", self.me)))
    }

    /// What the call app showed at `at_ms` (recording time).
    pub fn feed(&mut self, at_ms: i64, seen: &[Seen]) {
        let mut talking: Vec<String> = Vec::new();
        for s in seen {
            if self.is_me(&s.name) {
                continue;
            }
            if !self.people.iter().any(|p| p.eq_ignore_ascii_case(&s.name)) {
                self.people.push(s.name.clone());
            }
            if s.talking && !talking.iter().any(|t| t.eq_ignore_ascii_case(&s.name)) {
                talking.push(s.name.clone());
            }
        }
        let mut still = Vec::new();
        for (name, start, last) in std::mem::take(&mut self.open) {
            if let Some(i) = talking.iter().position(|t| t.eq_ignore_ascii_case(&name)) {
                talking.remove(i);
                still.push((name, start, at_ms));
            } else if at_ms - last <= GAP_MS {
                still.push((name, start, last));
            } else {
                self.done.push(Talking { name, start_ms: start, end_ms: last + SAMPLE.as_millis() as i64 / 2 });
            }
        }
        for name in talking {
            still.push((name, at_ms, at_ms));
        }
        self.open = still;
    }

    /// Everyone shown (not you) and every talking span.
    pub fn finish(mut self) -> (Vec<String>, Vec<Talking>) {
        for (name, start, last) in std::mem::take(&mut self.open) {
            self.done.push(Talking { name, start_ms: start, end_ms: last + SAMPLE.as_millis() as i64 / 2 });
        }
        self.done.sort_by_key(|t| t.start_ms);
        (self.people, self.done)
    }
}

pub fn enabled(state: &AppState) -> bool {
    state
        .db()
        .ok()
        .and_then(|db| db.get_setting(SETTING_CALL_NAMES).ok().flatten())
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

/// Notes who the call app shows during this recording, until it ends.
pub fn spawn(app: AppHandle, meeting_id: String) {
    if !platform::SUPPORTED {
        return;
    }
    std::thread::Builder::new()
        .name("wisp-call-names".into())
        .spawn(move || capture(app, meeting_id))
        .ok();
}

fn capture(app: AppHandle, meeting_id: String) {
    let my_name = crate::profile::get(&app.state::<AppState>()).name;
    let mut timeline = Timeline::new(&my_name);
    let mut scanner = platform::Scanner::default();
    let mut shown_in: Option<String> = None;
    while let Some((at_ms, paused)) = crate::recording::position(&app, &meeting_id) {
        let state = app.state::<AppState>();
        let seen = if !paused && enabled(&state) && crate::call_mute::trusted(false) {
            scanner.sample().map(|(name, seen)| {
                shown_in.get_or_insert(name);
                seen
            })
        } else {
            None
        };
        timeline.feed(at_ms as i64, &seen.unwrap_or_default());
        std::thread::sleep(SAMPLE);
    }
    let (people, talking) = timeline.finish();
    let Some(app_name) = shown_in else { return };
    if people.is_empty() {
        return;
    }
    let state = app.state::<AppState>();
    let Ok(db) = state.db() else { return };
    if let Err(e) = db.save_call_names(&meeting_id, &app_name, &people, &talking) {
        tracing::warn!(error = %e, "names from the call app not saved");
        return;
    }
    // The transcript may already be there (a short call); name it now too.
    let named = db.name_speakers_from_call(&meeting_id).unwrap_or(0);
    let _ = db.log_privacy_event(
        "call_names_noted",
        Some(&meeting_id),
        Some(&format!("{} people and {} talking moments shown by {app_name}, kept on this computer", people.len(), talking.len())),
    );
    drop(db);
    tracing::info!(app = %app_name, people = people.len(), talking = talking.len(), named, "noted who the call app showed");
}

#[cfg(target_os = "macos")]
mod platform {
    use std::collections::VecDeque;
    use std::time::{Duration, Instant};

    use super::{parse, Seen};
    use crate::ax::{self, Element};
    use crate::call_mute::APPS;

    pub const SUPPORTED: bool = true;
    const RESCAN: Duration = Duration::from_secs(5);
    const BUDGET_NODES: usize = 15_000;
    const BUDGET_TIME: Duration = Duration::from_millis(1200);
    const MAX_PEOPLE: usize = 300;

    #[derive(Default)]
    pub struct Scanner {
        app: Option<&'static str>,
        people: Vec<Element>,
        last_scan: Option<Instant>,
    }

    // SAFETY: AXUIElement references may be used from any thread; the
    // Scanner lives on its own thread.
    unsafe impl Send for Scanner {}

    fn read(el: &Element) -> Option<Seen> {
        let labels = ax::labels(el);
        if labels.is_empty() {
            return None;
        }
        parse(&labels.join(", ")).or_else(|| labels.iter().find_map(|l| parse(l)))
    }

    /// Bounded walk of one app's windows for elements labelled as people.
    fn find_people(pid: libc::pid_t) -> Vec<Element> {
        let app = ax::app(pid, true);
        let started = Instant::now();
        let mut queue: VecDeque<Element> = ax::windows(&app).into();
        let mut found = Vec::new();
        let mut seen = 0usize;
        while let Some(el) = queue.pop_front() {
            seen += 1;
            if seen > BUDGET_NODES || started.elapsed() > BUDGET_TIME || found.len() >= MAX_PEOPLE {
                break;
            }
            if read(&el).is_some() {
                found.push(el);
                continue;
            }
            queue.extend(ax::children(&el));
        }
        found
    }

    impl Scanner {
        /// Who the call app shows now: (app name, people).
        pub fn sample(&mut self) -> Option<(String, Vec<Seen>)> {
            if self.last_scan.is_none_or(|t| t.elapsed() > RESCAN) {
                self.last_scan = Some(Instant::now());
                self.app = None;
                self.people.clear();
                for (name, ids) in APPS {
                    let Some(pid) = ax::running(ids) else { continue };
                    let people = find_people(pid);
                    if !people.is_empty() {
                        self.app = Some(name);
                        self.people = people;
                        break;
                    }
                }
            }
            let app = self.app?;
            let seen: Vec<Seen> = self.people.iter().filter_map(read).collect();
            Some((app.to_string(), seen))
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    use super::Seen;

    pub const SUPPORTED: bool = false;

    #[derive(Default)]
    pub struct Scanner(());

    impl Scanner {
        pub fn sample(&mut self) -> Option<(String, Vec<Seen>)> {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(name: &str, talking: bool) -> Option<Seen> {
        Some(Seen { name: name.into(), talking })
    }

    #[test]
    fn reads_participant_labels() {
        assert_eq!(parse("Priya Raman, Unmuted, Speaking"), seen("Priya Raman", true));
        assert_eq!(parse("Priya Raman, Muted"), seen("Priya Raman", false));
        assert_eq!(parse("Arun Kumar (Guest), Video off"), seen("Arun Kumar", false));
        assert_eq!(parse("Arun Kumar, Computer audio unmuted, Video on"), seen("Arun Kumar", false));
        assert_eq!(parse("Priya is speaking"), seen("Priya", true));
        assert_eq!(parse("Speaking: Priya Raman"), seen("Priya Raman", true));
        assert_eq!(parse("Priya Raman, not speaking"), seen("Priya Raman", false));
    }

    #[test]
    fn ignores_you_controls_and_messages() {
        for l in [
            "Srinivasan (You), Unmuted",
            "Mute, Ctrl+Shift+M",
            "Mute (⌘+Shift+M)",
            "Leave",
            "Chat, 3 new messages",
            "Raise hand, Ctrl+Shift+K",
            "Camera, Video off",
            "Priya: can you share the deck?",
            "Priya Raman",
            "",
        ] {
            assert_eq!(parse(l), None, "{l}");
        }
    }

    #[test]
    fn timeline_keeps_turns_and_leaves_you_out() {
        let mut t = Timeline::new("Srinivasan");
        let p = |talking| Seen { name: "Priya".into(), talking };
        let me = Seen { name: "Srinivasan D".into(), talking: true };
        t.feed(0, &[p(true), me.clone()]);
        t.feed(500, &[p(true)]);
        t.feed(1000, &[p(false)]); // a short drop is the same turn
        t.feed(1500, &[p(true)]);
        t.feed(2000, &[p(false)]);
        t.feed(5000, &[p(false)]); // ended
        t.feed(6000, &[p(true)]);
        let (people, talking) = t.finish();
        assert_eq!(people, vec!["Priya".to_string()]);
        assert_eq!(
            talking,
            vec![
                Talking { name: "Priya".into(), start_ms: 0, end_ms: 1750 },
                Talking { name: "Priya".into(), start_ms: 6000, end_ms: 6250 },
            ]
        );
    }
}
