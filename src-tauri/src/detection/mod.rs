//! Automatic meeting detection (FR-04) and recording policies (FR-05.01–04).
//! A background thread asks the OS every two seconds which call apps are
//! using the microphone and feeds the answer to the state machine. Capture
//! itself never depends on this: detection only starts and stops the same
//! recording the user could start by hand.

pub mod machine;
pub mod probe;

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::error::{AppError, AppResult};
use crate::state::AppState;
use machine::{Action, Answer, CallApp, Config, Detector, Phase, Policy};

pub const EVENT_STATE: &str = "detection://state";
pub const PROMPT_LABEL: &str = "detect";

pub const SETTING_POLICY: &str = "detection.policy";
pub const SETTING_ALLOW: &str = "detection.allow";
pub const SETTING_BLOCK: &str = "detection.block";
pub const SETTING_END_AFTER: &str = "detection.endAfterSecs";

const TICK: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DetectionStatus {
    pub policy: Policy,
    /// "off" (manual only), "watching", "potential", "asking", "recording" or "unsupported".
    pub state: String,
    pub app: Option<CallApp>,
    /// Why detection can't run on this computer.
    pub note: Option<String>,
    /// The calendar event on now, when a call is found.
    pub event: Option<String>,
}

pub struct DetectionState {
    detector: Mutex<Detector>,
    status: Mutex<DetectionStatus>,
}

fn list(v: Option<serde_json::Value>) -> Vec<String> {
    v.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

fn config(app: &AppHandle) -> Config {
    let mut cfg = Config::default();
    if let Ok(db) = app.state::<AppState>().db() {
        cfg.policy = db.get_setting(SETTING_POLICY).ok().flatten().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        cfg.allow = list(db.get_setting(SETTING_ALLOW).ok().flatten());
        cfg.block = list(db.get_setting(SETTING_BLOCK).ok().flatten());
        if let Some(secs) = db.get_setting(SETTING_END_AFTER).ok().flatten().and_then(|v| v.as_u64()) {
            cfg.end_after = Duration::from_secs(secs.clamp(10, 1800));
        }
    }
    cfg
}

fn active_meeting(app: &AppHandle) -> Option<String> {
    app.state::<AppState>().active().ok().and_then(|a| a.as_ref().map(|a| a.meeting_id.clone()))
}

pub fn spawn(app: AppHandle) {
    app.manage(DetectionState {
        detector: Mutex::new(Detector::default()),
        status: Mutex::new(DetectionStatus { policy: Policy::Ask, state: "watching".into(), app: None, note: None, event: None }),
    });
    std::thread::Builder::new()
        .name("wisp-detection".into())
        .spawn(move || loop {
            let cfg = config(&app);
            let (users, note) = if cfg.policy == Policy::Manual {
                (Vec::new(), None)
            } else {
                match probe::probe() {
                    probe::Probe::Apps(a) => (a, None),
                    probe::Probe::Unsupported(why) => (Vec::new(), Some(why)),
                }
            };
            let actions = {
                let st = app.state::<DetectionState>();
                let mut d = st.detector.lock().unwrap_or_else(|e| e.into_inner());
                d.tick(Instant::now(), &users, active_meeting(&app).as_deref(), &cfg)
            };
            run_actions(&app, actions);
            publish(&app, &cfg, note);
            std::thread::sleep(TICK);
        })
        .expect("spawn detection thread");
}

fn publish(app: &AppHandle, cfg: &Config, note: Option<String>) {
    let st = app.state::<DetectionState>();
    let phase = st.detector.lock().unwrap_or_else(|e| e.into_inner()).phase.clone();
    let (state, call) = match (&phase, cfg.policy, &note) {
        (_, Policy::Manual, _) => ("off", None),
        (Phase::Idle, _, Some(_)) => ("unsupported", None),
        (Phase::Idle, _, None) => ("watching", None),
        (Phase::Potential { app, .. }, ..) => ("potential", Some(app.clone())),
        (Phase::Asking { app }, ..) => ("asking", Some(app.clone())),
        (Phase::Starting { app } | Phase::Recording { app, .. }, ..) => ("recording", Some(app.clone())),
    };
    let event = match call {
        Some(_) => crate::calendar::current(&app.state::<crate::state::AppState>(), chrono::Utc::now()).map(|e| e.title),
        None => None,
    };
    let status = DetectionStatus { policy: cfg.policy, state: state.into(), app: call, note, event };
    let mut cur = st.status.lock().unwrap_or_else(|e| e.into_inner());
    if *cur != status {
        *cur = status.clone();
        drop(cur);
        crate::tray::reflect_detection(app, &status);
        let _ = app.emit(EVENT_STATE, status);
    }
}

fn run_actions(app: &AppHandle, actions: Vec<Action>) {
    for a in actions {
        match a {
            Action::Ask(call) => show_prompt(app, &call),
            Action::WithdrawAsk => close_prompt(app),
            Action::Start(call) => start_recording(app, &call),
            Action::Stop { meeting_id, app: call } => {
                if active_meeting(app).as_deref() == Some(meeting_id.as_str()) {
                    match crate::recording::stop(app) {
                        Ok(_) => crate::notify::send(app, "Call ended", &format!("Wisp stopped recording your {} call.", call.name)),
                        Err(e) => tracing::warn!(error = %e, "could not stop the detected recording"),
                    }
                }
            }
            Action::Allow(key) => {
                let _ = edit_list(app, SETTING_ALLOW, &key, true).and_then(|_| edit_list(app, SETTING_BLOCK, &key, false));
            }
            Action::Block(key) => {
                let _ = edit_list(app, SETTING_BLOCK, &key, true).and_then(|_| edit_list(app, SETTING_ALLOW, &key, false));
            }
        }
    }
}

fn edit_list(app: &AppHandle, setting: &str, key: &str, add: bool) -> AppResult<()> {
    let db = app.state::<AppState>();
    let db = db.db()?;
    let mut v = list(db.get_setting(setting)?);
    v.retain(|k| k != key);
    if add {
        v.push(key.to_string());
    }
    db.set_setting(setting, &serde_json::json!(v))?;
    Ok(())
}

fn start_recording(app: &AppHandle, call: &CallApp) {
    // Devices are opened on the main thread, as for the tray and shortcut.
    let (tx, rx) = std::sync::mpsc::channel();
    let handle = app.clone();
    let res = app.run_on_main_thread(move || {
        let _ = tx.send(crate::recording::start_from(&handle, None, wisp_storage::SOURCE_AUTO));
    });
    let result = match res {
        Ok(()) => rx.recv_timeout(Duration::from_secs(30)).unwrap_or_else(|_| Err(AppError::msg("timed out starting the recording"))),
        Err(e) => Err(AppError::msg(e.to_string())),
    };
    let st = app.state::<DetectionState>();
    match result {
        Ok(meeting) => {
            st.detector.lock().unwrap_or_else(|e| e.into_inner()).started(Some(meeting.id.clone()), Instant::now());
            if let Ok(db) = app.state::<AppState>().db() {
                let _ = db.log_privacy_event("recording_started_by_detection", Some(&meeting.id), Some(&call.name));
            }
            crate::notify::send(app, "Recording", &format!("Wisp is recording your {} call on this computer.", call.name));
        }
        Err(e) => {
            st.detector.lock().unwrap_or_else(|e| e.into_inner()).started(None, Instant::now());
            tracing::warn!(error = %e, "detected call not recorded");
            crate::notify::send(app, "Couldn't record the call", &e.to_string());
        }
    }
}

/// Size of the "Record this call?" window, in points: a notification-sized
/// card, like the ones macOS shows at the top right.
const PROMPT_SIZE: (f64, f64) = (392.0, 92.0);

/// On macOS the prompt is a rounded glass card like a system notification:
/// Liquid Glass on macOS 26 and later, the Popover material before that
/// (ADR 0013). Other systems keep an ordinary opaque window.
#[cfg(target_os = "macos")]
fn glass(b: WebviewWindowBuilder<'_, tauri::Wry, AppHandle>) -> WebviewWindowBuilder<'_, tauri::Wry, AppHandle> {
    use tauri::utils::config::WindowEffectsConfig;
    use tauri::window::{Effect, EffectState};
    b.transparent(true).effects(WindowEffectsConfig {
        effects: vec![Effect::LiquidGlassRegular, Effect::Popover],
        state: Some(EffectState::Active),
        radius: Some(18.0),
        ..Default::default()
    })
}

#[cfg(not(target_os = "macos"))]
fn glass(b: WebviewWindowBuilder<'_, tauri::Wry, AppHandle>) -> WebviewWindowBuilder<'_, tauri::Wry, AppHandle> {
    b
}

/// The page the prompt loads; `glass` tells it to draw on the glass.
fn prompt_url(preview: bool) -> String {
    let glass = cfg!(target_os = "macos");
    match (preview, glass) {
        (true, true) => "index.html?preview&glass",
        (true, false) => "index.html?preview",
        (false, true) => "index.html?glass",
        (false, false) => "index.html",
    }
    .into()
}

/// A small, always-on-top window that doesn't take focus from the call.
fn show_prompt(app: &AppHandle, call: &CallApp) {
    open_prompt(app, format!("Record {} call?", call.name), prompt_url(false));
}

/// Shows the prompt with a sample call (Settings → Recording), so people can
/// see what Wisp will ask. Answering it changes nothing: with no question
/// pending, `answer` only closes the window. A real call replaces the sample.
pub fn preview(app: &AppHandle) {
    open_prompt(app, "Record this call?".into(), prompt_url(true));
}

fn open_prompt(app: &AppHandle, title: String, url: String) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = handle.get_webview_window(PROMPT_LABEL) {
            let _ = w.show();
            return;
        }
        let (w, h) = PROMPT_SIZE;
        let mut b = glass(WebviewWindowBuilder::new(&handle, PROMPT_LABEL, WebviewUrl::App(url.into())))
            .title(title)
            .inner_size(w, h)
            .resizable(false)
            .minimizable(false)
            .maximizable(false)
            .decorations(false)
            .always_on_top(true)
            .visible_on_all_workspaces(true)
            .skip_taskbar(true)
            .focused(false)
            // The window never takes focus, so let the first click press a
            // button instead of only activating the window (macOS).
            .accept_first_mouse(true)
            .shadow(true);
        if let Ok(Some(m)) = handle.primary_monitor() {
            let scale = m.scale_factor();
            let size = m.size().to_logical::<f64>(scale);
            let pos = m.position().to_logical::<f64>(scale);
            b = b.position(pos.x + size.width - w - 12.0, pos.y + 38.0);
        }
        if let Err(e) = b.build() {
            tracing::warn!(error = %e, "could not show the recording prompt");
        }
    });
}

fn close_prompt(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = handle.get_webview_window(PROMPT_LABEL) {
            let _ = w.close();
        }
    });
}

pub fn status(app: &AppHandle) -> DetectionStatus {
    app.try_state::<DetectionState>()
        .map(|s| s.status.lock().unwrap_or_else(|e| e.into_inner()).clone())
        .unwrap_or(DetectionStatus { policy: Policy::Ask, state: "watching".into(), app: None, note: None, event: None })
}

pub fn answer(app: &AppHandle, answer: Answer) -> AppResult<()> {
    let st = app.state::<DetectionState>();
    let actions = st.detector.lock().unwrap_or_else(|e| e.into_inner()).answer(answer, Instant::now());
    if actions.is_empty() {
        // The question had already gone (the call ended); just tidy up.
        close_prompt(app);
        return Ok(());
    }
    let handle = app.clone();
    // Starting a recording waits for the main thread, so not on this one.
    std::thread::spawn(move || {
        run_actions(&handle, actions);
        let cfg = config(&handle);
        publish(&handle, &cfg, None);
    });
    Ok(())
}
