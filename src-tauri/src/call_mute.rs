//! Follows the call app's mute button while recording.
//!
//! When you mute yourself in Teams, Zoom or another call app, you may be
//! talking to people in the room, so your side shouldn't be recorded either.
//! Wisp reads the call app's own mute control through macOS Accessibility (the
//! person grants it once) and records your side as silence while the app
//! shows you muted. Only the labels and states of mute controls are read:
//! never messages, names or anything else in the app.
//!
//! The control is found once (a bounded walk of the app's windows and menu
//! bar), then only its label is re-read every few hundred milliseconds.

// Reading the call app is macOS-only for now; elsewhere these helpers are
// only exercised by the tests.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::state::AppState;

/// Follow the call app's mute (default on; needs Accessibility on macOS).
pub const SETTING_FOLLOW_MUTE: &str = "audio.followCallMute";

/// How often the mute control's state is re-read.
const POLL: Duration = Duration::from_millis(300);
/// How often apps without a known mute control are searched again.
const SEARCH_EVERY: Duration = Duration::from_secs(3);

/// Call apps whose mute control Wisp reads: (name shown, bundle ids).
pub const APPS: &[(&str, &[&str])] = &[
    ("Teams", &["com.microsoft.teams2", "com.microsoft.teams"]),
    ("Zoom", &["us.zoom.xos"]),
    ("Webex", &["Cisco-Systems.Spark", "com.webex.meetingmanager"]),
    ("Slack", &["com.tinyspeck.slackmacgap"]),
    ("Discord", &["com.hnc.Discord"]),
    ("WhatsApp", &["net.whatsapp.WhatsApp", "desktop.WhatsApp"]),
    ("FaceTime", &["com.apple.FaceTime"]),
    ("Skype", &["com.skype.skype"]),
];

/// Words that mean a control is about someone or something other than your
/// own microphone ("Mute all", "Ask all to unmute", "Mute notifications"…).
const NOT_MINE: &[&str] = &[
    "all", "everyone", "participant", "others", "attendee", "person", "people", "notification", "chat", "channel",
    "conversation", "thread", "speaker", "video", "camera", "sound", "ring", "ringtone", "alert", "tab", "site", "member",
    "guest", "host", "audience",
];

fn words(l: &str) -> impl Iterator<Item = &str> {
    l.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty())
}

fn about_someone_else(l: &str) -> bool {
    words(l).any(|w| NOT_MINE.iter().any(|n| w == *n || w.strip_suffix('s') == Some(n)))
}

/// Whether a control's label says you are muted (`Some(true)`), unmuted
/// (`Some(false)`), or isn't your microphone's mute control (`None`).
/// A button names the action it would take: "Unmute" means you're muted.
pub fn classify(label: &str) -> Option<bool> {
    let l = label.trim().to_lowercase();
    if l.is_empty() || l.chars().count() > 80 || about_someone_else(&l) {
        return None;
    }
    let first = words(&l).next()?;
    if first == "unmute" || l.contains("turn on microphone") || l.contains("turn on mic") || l.contains("unmute mic") {
        return Some(true);
    }
    if first == "mute" || l.contains("turn off microphone") || l.contains("turn off mic") {
        return Some(false);
    }
    None
}

/// A toggle (checkbox) keeps its label and changes its value: "Mute" checked
/// means muted; "Microphone"/"Mic" checked means the mic is on.
pub fn classify_toggle(label: &str, on: bool) -> Option<bool> {
    let l = label.trim().to_lowercase();
    if about_someone_else(&l) {
        return None;
    }
    match l.as_str() {
        "mute" | "mute microphone" | "mute mic" | "mute audio" => Some(on),
        "microphone" | "mic" | "audio" | "microphone on" | "mic on" => Some(!on),
        _ => None,
    }
}

/// Whether Wisp may read other apps through Accessibility. With `prompt`,
/// macOS asks the person (once) and lists Wisp in Privacy → Accessibility.
pub fn trusted(prompt: bool) -> bool {
    platform::trusted(prompt)
}

pub fn enabled(state: &AppState) -> bool {
    state
        .db()
        .ok()
        .and_then(|db| db.get_setting(SETTING_FOLLOW_MUTE).ok().flatten())
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

/// Follows the call app's mute for this recording, until it ends.
pub fn spawn(app: AppHandle, meeting_id: String) {
    if !platform::SUPPORTED {
        return;
    }
    std::thread::Builder::new()
        .name("wisp-call-mute".into())
        .spawn(move || follow(app, meeting_id))
        .ok();
}

fn still_recording(app: &AppHandle, meeting_id: &str) -> bool {
    let state = app.state::<AppState>();
    let active = state.active();
    matches!(active.as_ref().ok().and_then(|a| a.as_ref()), Some(a) if a.meeting_id == meeting_id)
}

/// What the recording bar says when a call app is open but Wisp may not read
/// it, so muting there would silently not silence your side.
pub fn blocked_note(app_name: &str) -> String {
    format!(
        "Wisp can’t see whether you’re muted in {app_name}, so your side is still recorded when you mute there. \
         Allow Wisp in System Settings → Privacy & Security → Accessibility. If Wisp is already listed, \
         remove it with − and add it again (needed after some updates)."
    )
}

fn follow(app: AppHandle, meeting_id: String) {
    let mut watcher = platform::Watcher::default();
    let mut current: Option<String> = None;
    let mut logged_found = std::collections::HashSet::new();
    let mut note: Option<String> = None;
    let mut notified = false;
    let mut last_check: Option<std::time::Instant> = None;
    while still_recording(&app, &meeting_id) {
        let state = app.state::<AppState>();
        let on = enabled(&state);
        let allowed = trusted(false);
        // Not allowed to read the call app: say so instead of recording a
        // muted person without a word (checked every few seconds).
        if last_check.is_none_or(|t| t.elapsed() >= SEARCH_EVERY) {
            last_check = Some(std::time::Instant::now());
            let wanted = if on && !allowed { platform::running_apps().first().map(|n| blocked_note(n)) } else { None };
            if wanted != note {
                if wanted.is_some() {
                    tracing::warn!("a call app is open but Wisp has no Accessibility access; can't follow its mute");
                    if !notified {
                        notified = true;
                        crate::notify::send(
                            &app,
                            "Wisp can’t see your mute in the call",
                            "Muting in the call app won’t silence your side. Allow Wisp in Privacy & Security → Accessibility.",
                        );
                    }
                }
                if crate::recording::set_mute_note(&app, wanted.clone()).is_err() {
                    break;
                }
                note = wanted;
            }
        }
        let muted_in = if on && allowed { watcher.muted_in() } else { None };
        for found in watcher.found_apps() {
            if logged_found.insert(found.clone()) {
                tracing::info!(app = %found, "following the call app's mute button");
            }
        }
        if muted_in != current {
            tracing::info!(muted_in = ?muted_in, "call app mute changed");
            if crate::recording::set_app_muted(&app, muted_in.clone()).is_err() {
                break;
            }
            current = muted_in;
        }
        std::thread::sleep(POLL);
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::collections::{HashMap, VecDeque};
    use std::time::Instant;

    use objc2_application_services::AXUIElement;

    use super::{classify, classify_toggle, APPS, SEARCH_EVERY};
    use crate::ax::{self, Element};

    pub const SUPPORTED: bool = true;

    /// Elements visited at most per search, and time spent at most.
    const BUDGET_NODES: usize = 12_000;
    const BUDGET_TIME: std::time::Duration = std::time::Duration::from_millis(1500);
    const ROLES: &[&str] = &["AXButton", "AXCheckBox", "AXMenuItem", "AXMenuButton", "AXToggle", "AXRadioButton"];

    pub fn trusted(prompt: bool) -> bool {
        ax::trusted(prompt)
    }

    /// The call apps that are running (no Accessibility needed to know).
    pub fn running_apps() -> Vec<&'static str> {
        APPS.iter().filter(|(_, ids)| ax::running(ids).is_some()).map(|(name, _)| *name).collect()
    }

    fn text(el: &AXUIElement, name: &str) -> Option<String> {
        ax::text(el, name)
    }

    fn children(el: &AXUIElement) -> Vec<Element> {
        ax::children(el)
    }

    /// The mute state a control shows, if it is your microphone's mute control.
    fn state_of(el: &AXUIElement) -> Option<bool> {
        let role = text(el, "AXRole")?;
        if !ROLES.contains(&role.as_str()) {
            return None;
        }
        let labels = ax::labels(el);
        if matches!(role.as_str(), "AXCheckBox" | "AXToggle") {
            let on = ax::number(el, "AXValue").map(|n| n != 0);
            if let Some(on) = on {
                if let Some(s) = labels.iter().find_map(|l| classify_toggle(l, on)) {
                    return Some(s);
                }
            }
        }
        labels.iter().find_map(|l| classify(l))
    }

    /// Bounded breadth-first search of an app's windows and menu bar.
    fn find_control(app: &AXUIElement) -> Option<(Element, bool)> {
        let started = Instant::now();
        let mut queue: VecDeque<Element> = children(app).into();
        let mut seen = 0usize;
        while let Some(el) = queue.pop_front() {
            seen += 1;
            if seen > BUDGET_NODES || started.elapsed() > BUDGET_TIME {
                break;
            }
            if let Some(muted) = state_of(&el) {
                return Some((el, muted));
            }
            queue.extend(children(&el));
        }
        None
    }

    struct Tracked {
        pid: libc::pid_t,
        element: Option<Element>,
        last_search: Option<Instant>,
        state: Option<bool>,
    }

    #[derive(Default)]
    pub struct Watcher {
        apps: HashMap<&'static str, Tracked>,
        last_scan: Option<Instant>,
    }

    // SAFETY: AXUIElement references may be used from any thread; the
    // Watcher lives on its own thread.
    unsafe impl Send for Watcher {}

    impl Watcher {
        fn scan(&mut self) {
            let mut running: HashMap<&'static str, libc::pid_t> = HashMap::new();
            for (name, ids) in APPS {
                if let Some(pid) = ax::running(ids) {
                    running.insert(name, pid);
                }
            }
            self.apps.retain(|name, t| running.get(name) == Some(&t.pid));
            for (name, pid) in running {
                self.apps.entry(name).or_insert_with(|| {
                    let _ = ax::app(pid, true);
                    Tracked { pid, element: None, last_search: None, state: None }
                });
            }
            self.last_scan = Some(Instant::now());
        }

        /// The call app showing you muted, if any (and none showing you unmuted).
        pub fn muted_in(&mut self) -> Option<String> {
            if self.last_scan.is_none_or(|t| t.elapsed() > SEARCH_EVERY) {
                self.scan();
            }
            for t in self.apps.values_mut() {
                t.state = t.element.as_ref().and_then(|el| state_of(el));
                if t.state.is_none() {
                    t.element = None;
                    if t.last_search.is_none_or(|s| s.elapsed() > SEARCH_EVERY) {
                        t.last_search = Some(Instant::now());
                        let app = ax::app(t.pid, false);
                        if let Some((el, muted)) = find_control(&app) {
                            t.element = Some(el);
                            t.state = Some(muted);
                        }
                    }
                }
            }
            let any_unmuted = self.apps.values().any(|t| t.state == Some(false));
            if any_unmuted {
                return None;
            }
            self.apps.iter().find(|(_, t)| t.state == Some(true)).map(|(n, _)| n.to_string())
        }

        /// Apps whose mute control was found.
        pub fn found_apps(&self) -> Vec<String> {
            self.apps.iter().filter(|(_, t)| t.element.is_some()).map(|(n, _)| n.to_string()).collect()
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    pub const SUPPORTED: bool = false;

    pub fn trusted(_prompt: bool) -> bool {
        false
    }

    pub fn running_apps() -> Vec<&'static str> {
        Vec::new()
    }

    #[derive(Default)]
    pub struct Watcher(());

    impl Watcher {
        pub fn muted_in(&mut self) -> Option<String> {
            None
        }
        pub fn found_apps(&self) -> Vec<String> {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_mute_buttons() {
        // Buttons name the action they'd take.
        assert_eq!(classify("Unmute (⌘+Shift+M)"), Some(true));
        assert_eq!(classify("Mute (⌘+Shift+M)"), Some(false));
        assert_eq!(classify("Unmute audio"), Some(true));
        assert_eq!(classify("Mute Audio"), Some(false));
        assert_eq!(classify("Unmute mic"), Some(true));
        assert_eq!(classify("Turn on microphone (⌘ + d)"), Some(true));
        assert_eq!(classify("Turn off microphone (⌘ + d)"), Some(false));
    }

    #[test]
    fn ignores_controls_about_others() {
        for l in [
            "Mute all",
            "Ask all to unmute",
            "Mute everyone",
            "Mute participants upon entry",
            "Mute notifications",
            "Mute chat",
            "Mute this conversation",
            "Mute speaker",
            "Mute sound",
            "Unmute video",
            "Microphone settings",
            "Leave",
            "",
        ] {
            assert_eq!(classify(l), None, "{l}");
        }
    }

    #[test]
    fn reads_toggles() {
        assert_eq!(classify_toggle("Mute", true), Some(true));
        assert_eq!(classify_toggle("Mute", false), Some(false));
        assert_eq!(classify_toggle("Microphone", true), Some(false));
        assert_eq!(classify_toggle("Mic", false), Some(true));
        assert_eq!(classify_toggle("Camera", true), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn checks_trust_without_asking() {
        let _ = trusted(false);
    }
}
