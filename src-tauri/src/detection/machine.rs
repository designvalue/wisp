//! Meeting detection state machine (FR-04), free of OS and UI so it can be
//! tested. Fed every tick with the apps currently using the microphone.
//!
//! idle → potential (a supported app holds the microphone) → confirmed (it
//! kept holding it for `confirm_after`: ask, or start if the policy allows)
//! → recording → (the app released the microphone for `end_after`) → stop,
//! after which the normal pipeline processes and completes the meeting.
//!
//! Opening an app never counts: only an app actively capturing the
//! microphone does (FR-04 acceptance).
//!
//! A recording started by hand (button, tray, shortcut, Coming up) is linked
//! to the call it covers when a call app holds the microphone at its start
//! or within `ADOPT_WINDOW`, and stops when that call ends, like a detected
//! one. A recording with no call (an in-person meeting) is never stopped.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// How long after a recording started by hand a call that appears is taken
/// as the call being recorded (people often press Record before joining).
pub const ADOPT_WINDOW: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CallApp {
    /// Stable id, e.g. "zoom", "teams", "chrome".
    pub key: String,
    /// Display name, e.g. "Zoom", "Google Chrome".
    pub name: String,
    /// A browser: the call is in a tab (Meet, Teams on the web…).
    pub browser: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Policy {
    /// FR-05.01 (default): ask every time.
    #[default]
    Ask,
    /// FR-05.02: record apps the user approved, ask for the rest.
    Approved,
    /// FR-05.03: record every supported call.
    All,
    /// FR-05.04: never detect; recording is started by hand only.
    Manual,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub policy: Policy,
    pub allow: Vec<String>,
    pub block: Vec<String>,
    /// How long an app must hold the microphone before it counts as a call.
    pub confirm_after: Duration,
    /// FR-04.10 inactivity threshold: how long the microphone must stay free
    /// before a call counts as ended. Also the reconnection grace (FR-04.08).
    pub end_after: Duration,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            policy: Policy::Ask,
            allow: Vec::new(),
            block: Vec::new(),
            confirm_after: Duration::from_secs(4),
            end_after: Duration::from_secs(60),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Answer {
    Record,
    /// Record, and record this app automatically from now on.
    AlwaysRecord,
    /// FR-04.05: not a meeting / not this time.
    NotNow,
    /// Never ask for this app again (block list).
    Never,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Ask(CallApp),
    WithdrawAsk,
    Start(CallApp),
    Stop { meeting_id: String, app: CallApp },
    Allow(String),
    Block(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Potential { app: CallApp, since: Instant },
    Asking { app: CallApp },
    /// Start was requested; waiting for the meeting id.
    Starting { app: CallApp },
    Recording { app: CallApp, meeting_id: String, absent_since: Option<Instant> },
}

#[derive(Debug)]
pub struct Detector {
    pub phase: Phase,
    /// Apps to leave alone until they have released the microphone for
    /// `end_after` (a dismissed call, or one the user stopped recording).
    quiet: HashMap<String, Instant>,
    /// A recording Wisp didn't start from detection, and when it was first seen.
    manual: Option<(String, Instant)>,
}

impl Default for Detector {
    fn default() -> Self {
        Self { phase: Phase::Idle, quiet: HashMap::new(), manual: None }
    }
}

impl Detector {
    /// `wisp_meeting`: the meeting Wisp is recording right now, if any.
    pub fn tick(&mut self, now: Instant, users: &[CallApp], wisp_meeting: Option<&str>, cfg: &Config) -> Vec<Action> {
        let present = |key: &str| users.iter().any(|u| u.key == key);
        self.quiet.retain(|key, last| {
            if present(key) {
                *last = now;
            }
            now.duration_since(*last) < cfg.end_after
        });
        let mut out = Vec::new();

        // A recording Wisp started for a detected call.
        if let Phase::Recording { app, meeting_id, absent_since } = &mut self.phase {
            if wisp_meeting != Some(meeting_id.as_str()) {
                // The user stopped or cancelled it: don't ask again for this call.
                self.quiet.insert(app.key.clone(), now);
                self.phase = Phase::Idle;
            } else if present(&app.key) {
                *absent_since = None;
                return out;
            } else {
                let since = *absent_since.get_or_insert(now);
                if now.duration_since(since) >= cfg.end_after {
                    out.push(Action::Stop { meeting_id: meeting_id.clone(), app: app.clone() });
                    self.phase = Phase::Idle;
                }
                return out;
            }
        }
        if let Phase::Starting { .. } = self.phase {
            return out;
        }

        // FR-04.07: Wisp is already recording (started by hand): no second
        // session, and the calls in it are not offered again afterwards.
        if let Some(meeting) = wisp_meeting {
            if matches!(self.phase, Phase::Asking { .. }) {
                out.push(Action::WithdrawAsk);
            }
            let first_seen = match &self.manual {
                Some((id, at)) if id == meeting => *at,
                _ => {
                    self.manual = Some((meeting.to_string(), now));
                    now
                }
            };
            // Link it to the call it covers, so it stops when the call ends.
            if cfg.policy != Policy::Manual && now.duration_since(first_seen) <= ADOPT_WINDOW {
                if let Some(app) = users.iter().find(|u| !cfg.block.contains(&u.key)) {
                    self.phase = Phase::Recording { app: app.clone(), meeting_id: meeting.to_string(), absent_since: None };
                    return out;
                }
            }
            for u in users {
                self.quiet.insert(u.key.clone(), now);
            }
            self.phase = Phase::Idle;
            return out;
        }

        let eligible = |u: &&CallApp| !cfg.block.contains(&u.key) && !self.quiet.contains_key(&u.key);
        match &self.phase {
            Phase::Asking { app } => {
                if cfg.policy == Policy::Manual || cfg.block.contains(&app.key) || !present(&app.key) {
                    // The call ended (or the user changed settings) before an answer.
                    out.push(Action::WithdrawAsk);
                    self.phase = Phase::Idle;
                }
            }
            Phase::Potential { app, since } => {
                let still = users.iter().filter(eligible).any(|u| u.key == app.key);
                if cfg.policy == Policy::Manual || !still {
                    self.phase = Phase::Idle;
                } else if now.duration_since(*since) >= cfg.confirm_after {
                    let app = app.clone();
                    if auto_records(&app, cfg) {
                        out.push(Action::Start(app.clone()));
                        self.phase = Phase::Starting { app };
                    } else {
                        out.push(Action::Ask(app.clone()));
                        self.phase = Phase::Asking { app };
                    }
                }
            }
            Phase::Idle => {
                if cfg.policy != Policy::Manual {
                    if let Some(app) = users.iter().find(eligible) {
                        self.phase = Phase::Potential { app: app.clone(), since: now };
                    }
                }
            }
            Phase::Starting { .. } | Phase::Recording { .. } => {}
        }
        out
    }

    pub fn answer(&mut self, answer: Answer, now: Instant) -> Vec<Action> {
        let Phase::Asking { app } = &self.phase else { return Vec::new() };
        let app = app.clone();
        let mut out = vec![Action::WithdrawAsk];
        match answer {
            Answer::Record | Answer::AlwaysRecord => {
                if answer == Answer::AlwaysRecord {
                    out.push(Action::Allow(app.key.clone()));
                }
                out.push(Action::Start(app.clone()));
                self.phase = Phase::Starting { app };
            }
            Answer::NotNow => {
                self.quiet.insert(app.key, now);
                self.phase = Phase::Idle;
            }
            Answer::Never => {
                out.push(Action::Block(app.key.clone()));
                self.quiet.insert(app.key, now);
                self.phase = Phase::Idle;
            }
        }
        out
    }

    /// The recording for a `Start` began (`Some`) or failed (`None`).
    pub fn started(&mut self, meeting_id: Option<String>, now: Instant) {
        if let Phase::Starting { app } = &self.phase {
            let app = app.clone();
            self.phase = match meeting_id {
                Some(meeting_id) => Phase::Recording { app, meeting_id, absent_since: None },
                None => {
                    self.quiet.insert(app.key, now);
                    Phase::Idle
                }
            };
        }
    }
}

fn auto_records(app: &CallApp, cfg: &Config) -> bool {
    match cfg.policy {
        Policy::Ask | Policy::Manual => false,
        Policy::Approved => cfg.allow.contains(&app.key),
        Policy::All => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zoom() -> CallApp {
        CallApp { key: "zoom".into(), name: "Zoom".into(), browser: false }
    }
    fn chrome() -> CallApp {
        CallApp { key: "chrome".into(), name: "Google Chrome".into(), browser: true }
    }
    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    struct Sim {
        d: Detector,
        t0: Instant,
        cfg: Config,
    }
    impl Sim {
        fn new(policy: Policy) -> Self {
            Self { d: Detector::default(), t0: Instant::now(), cfg: Config { policy, ..Config::default() } }
        }
        fn at(&mut self, secs: u64, users: &[CallApp], rec: Option<&str>) -> Vec<Action> {
            self.d.tick(self.t0 + s(secs), users, rec, &self.cfg)
        }
    }

    #[test]
    fn ask_policy_asks_after_confirmation_and_never_starts_alone() {
        let mut x = Sim::new(Policy::Ask);
        assert!(x.at(0, &[zoom()], None).is_empty());
        assert!(matches!(x.d.phase, Phase::Potential { .. }));
        assert!(x.at(2, &[zoom()], None).is_empty(), "a brief microphone check is not a call");
        assert_eq!(x.at(4, &[zoom()], None), vec![Action::Ask(zoom())]);
        assert!(x.at(30, &[zoom()], None).is_empty(), "asks once");
        // The call ends before an answer: the question goes away.
        assert_eq!(x.at(32, &[], None), vec![Action::WithdrawAsk]);
        assert_eq!(x.d.phase, Phase::Idle);
    }

    #[test]
    fn a_short_microphone_use_is_ignored() {
        let mut x = Sim::new(Policy::All);
        x.at(0, &[zoom()], None);
        assert!(x.at(2, &[], None).is_empty());
        assert_eq!(x.d.phase, Phase::Idle);
        assert!(x.at(6, &[], None).is_empty());
    }

    #[test]
    fn record_answer_records_and_the_call_end_stops_after_the_threshold() {
        let mut x = Sim::new(Policy::Ask);
        x.at(0, &[zoom()], None);
        x.at(4, &[zoom()], None);
        let a = x.d.answer(Answer::Record, x.t0 + s(6));
        assert_eq!(a, vec![Action::WithdrawAsk, Action::Start(zoom())]);
        x.d.started(Some("m1".into()), x.t0 + s(7));
        assert!(x.at(10, &[zoom()], Some("m1")).is_empty());
        // FR-04.08: a short drop (rejoining) keeps the same recording.
        assert!(x.at(20, &[], Some("m1")).is_empty());
        assert!(x.at(50, &[zoom()], Some("m1")).is_empty());
        assert!(x.at(60, &[], Some("m1")).is_empty());
        assert!(x.at(119, &[], Some("m1")).is_empty());
        assert_eq!(x.at(120, &[], Some("m1")), vec![Action::Stop { meeting_id: "m1".into(), app: zoom() }]);
        assert_eq!(x.d.phase, Phase::Idle);
    }

    #[test]
    fn inactivity_threshold_is_configurable() {
        let mut x = Sim::new(Policy::All);
        x.cfg.end_after = s(15);
        x.at(0, &[zoom()], None);
        assert_eq!(x.at(4, &[zoom()], None), vec![Action::Start(zoom())]);
        x.d.started(Some("m".into()), x.t0 + s(4));
        x.at(10, &[], Some("m"));
        assert_eq!(x.at(25, &[], Some("m")).len(), 1);
    }

    #[test]
    fn approved_policy_records_only_approved_apps() {
        let mut x = Sim::new(Policy::Approved);
        x.cfg.allow = vec!["zoom".into()];
        x.at(0, &[chrome()], None);
        assert_eq!(x.at(5, &[chrome()], None), vec![Action::Ask(chrome())]);
        let mut y = Sim::new(Policy::Approved);
        y.cfg.allow = vec!["zoom".into()];
        y.at(0, &[zoom()], None);
        assert_eq!(y.at(5, &[zoom()], None), vec![Action::Start(zoom())]);
    }

    #[test]
    fn always_record_adds_the_app_to_the_allow_list() {
        let mut x = Sim::new(Policy::Ask);
        x.at(0, &[zoom()], None);
        x.at(4, &[zoom()], None);
        assert_eq!(x.d.answer(Answer::AlwaysRecord, x.t0 + s(5)), vec![Action::WithdrawAsk, Action::Allow("zoom".into()), Action::Start(zoom())]);
    }

    #[test]
    fn not_now_ignores_this_call_until_the_app_lets_go() {
        let mut x = Sim::new(Policy::Ask);
        x.at(0, &[zoom()], None);
        x.at(4, &[zoom()], None);
        assert_eq!(x.d.answer(Answer::NotNow, x.t0 + s(5)), vec![Action::WithdrawAsk]);
        for t in (6..200).step_by(2) {
            assert!(x.at(t, &[zoom()], None).is_empty(), "no new question during the same call");
        }
        // After the app has been off the microphone for the threshold, a new call asks again.
        x.at(200, &[], None);
        x.at(262, &[], None);
        x.at(264, &[zoom()], None);
        assert_eq!(x.at(268, &[zoom()], None), vec![Action::Ask(zoom())]);
    }

    #[test]
    fn never_blocks_the_app() {
        let mut x = Sim::new(Policy::Ask);
        x.at(0, &[zoom()], None);
        x.at(4, &[zoom()], None);
        assert_eq!(x.d.answer(Answer::Never, x.t0 + s(5)), vec![Action::WithdrawAsk, Action::Block("zoom".into())]);
        x.cfg.block = vec!["zoom".into()];
        x.at(400, &[], None);
        assert!(x.at(500, &[zoom()], None).is_empty());
        assert!(x.at(510, &[zoom()], None).is_empty());
        assert_eq!(x.d.phase, Phase::Idle);
    }

    #[test]
    fn blocked_app_does_not_hide_another_call() {
        let mut x = Sim::new(Policy::Ask);
        x.cfg.block = vec!["chrome".into()];
        x.at(0, &[chrome(), zoom()], None);
        assert_eq!(x.at(4, &[chrome(), zoom()], None), vec![Action::Ask(zoom())]);
    }

    #[test]
    fn no_duplicate_session_while_wisp_is_recording() {
        let mut x = Sim::new(Policy::All);
        assert!(x.at(0, &[zoom()], Some("manual")).is_empty());
        assert!(x.at(10, &[zoom()], Some("manual")).is_empty());
        // After the user stops their own recording, the same call is not offered again.
        assert!(x.at(20, &[zoom()], None).is_empty());
        assert!(x.at(30, &[zoom()], None).is_empty());
        assert_eq!(x.d.phase, Phase::Idle);
    }

    #[test]
    fn a_recording_started_by_hand_stops_when_its_call_ends() {
        let mut x = Sim::new(Policy::Ask);
        assert!(x.at(0, &[zoom()], Some("m")).is_empty());
        assert!(x.at(600, &[zoom()], Some("m")).is_empty(), "still in the call");
        assert!(x.at(602, &[], Some("m")).is_empty(), "the call left the microphone");
        assert!(x.at(640, &[], Some("m")).is_empty(), "waits out the quiet time");
        assert_eq!(x.at(662, &[], Some("m")), vec![Action::Stop { meeting_id: "m".into(), app: zoom() }]);
        assert_eq!(x.d.phase, Phase::Idle);
        assert!(x.at(664, &[], None).is_empty());
    }

    #[test]
    fn record_pressed_before_joining_still_stops_with_the_call() {
        let mut x = Sim::new(Policy::Ask);
        assert!(x.at(0, &[], Some("m")).is_empty());
        assert!(x.at(120, &[chrome()], Some("m")).is_empty(), "joined two minutes later");
        assert!(x.at(1800, &[chrome()], Some("m")).is_empty());
        assert!(x.at(1802, &[], Some("m")).is_empty());
        assert_eq!(x.at(1862, &[], Some("m")), vec![Action::Stop { meeting_id: "m".into(), app: chrome() }]);
    }

    #[test]
    fn an_in_person_recording_is_never_stopped() {
        let mut x = Sim::new(Policy::Ask);
        for t in (0..3600).step_by(60) {
            assert!(x.at(t, &[], Some("m")).is_empty());
        }
        // A call that starts long after is not the one being recorded.
        for t in (3600..3800).step_by(20) {
            assert!(x.at(t, &[zoom()], Some("m")).is_empty());
        }
        for t in (3800..4000).step_by(20) {
            assert!(x.at(t, &[], Some("m")).is_empty());
        }
        assert_eq!(x.d.phase, Phase::Idle);
    }

    #[test]
    fn manual_policy_never_stops_a_recording() {
        let mut x = Sim::new(Policy::Manual);
        x.at(0, &[zoom()], Some("m"));
        for t in (2..300).step_by(10) {
            assert!(x.at(t, &[], Some("m")).is_empty());
        }
    }

    #[test]
    fn stopping_a_linked_recording_by_hand_is_respected() {
        let mut x = Sim::new(Policy::All);
        x.at(0, &[zoom()], Some("m"));
        assert!(x.at(10, &[zoom()], None).is_empty(), "user stopped it");
        assert!(x.at(20, &[zoom()], None).is_empty(), "no new recording for the same call");
        assert_eq!(x.d.phase, Phase::Idle);
    }

    #[test]
    fn a_question_is_withdrawn_when_the_user_starts_recording() {
        let mut x = Sim::new(Policy::Ask);
        x.at(0, &[zoom()], None);
        x.at(4, &[zoom()], None);
        assert_eq!(x.at(6, &[zoom()], Some("m")), vec![Action::WithdrawAsk]);
    }

    #[test]
    fn stopping_a_detected_recording_by_hand_is_respected() {
        let mut x = Sim::new(Policy::All);
        x.at(0, &[zoom()], None);
        x.at(4, &[zoom()], None);
        x.d.started(Some("m".into()), x.t0 + s(4));
        assert!(x.at(10, &[zoom()], None).is_empty(), "user stopped it");
        assert!(x.at(20, &[zoom()], None).is_empty(), "and it is not restarted");
        assert_eq!(x.d.phase, Phase::Idle);
    }

    #[test]
    fn failed_start_does_not_retry_in_a_loop() {
        let mut x = Sim::new(Policy::All);
        x.at(0, &[zoom()], None);
        x.at(4, &[zoom()], None);
        x.d.started(None, x.t0 + s(4));
        for t in (6..60).step_by(2) {
            assert!(x.at(t, &[zoom()], None).is_empty());
        }
    }

    #[test]
    fn manual_policy_never_detects() {
        let mut x = Sim::new(Policy::Manual);
        for t in (0..30).step_by(2) {
            assert!(x.at(t, &[zoom()], None).is_empty());
        }
        assert_eq!(x.d.phase, Phase::Idle);
        assert!(x.d.answer(Answer::Record, x.t0).is_empty());
    }
}
