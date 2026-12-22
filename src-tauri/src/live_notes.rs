//! Live notes: while a meeting is recorded, Wisp AI reads the live transcript
//! every few minutes and keeps short notes (what's being discussed, decisions,
//! action items, open questions) on the meeting's Summary tab.
//!
//! - On this computer only: never a cloud provider, nothing is sent.
//! - Same checks as a summary: every point links to what was said; owners and
//!   deadlines only when someone said them.
//! - Kept in memory, not saved: the real summary is written after the meeting
//!   from the full transcript, and replaces them.
//! - Its own engine process, in its own thread: a slow or failed run never
//!   touches the recording or the live transcript.
//! - Light on the computer: the call app and the live transcript come first,
//!   so it uses a small context and a few cores, and its engine is closed
//!   between updates instead of holding gigabytes for the whole meeting.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use wisp_llm::client::{EngineProcess, Killer};
use wisp_llm::harness::{self, Options};

use crate::error::{AppError, AppResult};
use crate::intelligence as intel;
use crate::state::AppState;

pub const SETTING: &str = "ai.liveNotes";
pub const EVENT: &str = "live-notes://updated";

/// First notes once there's something to note; then at most this often.
const FIRST_AFTER: Duration = Duration::from_secs(90);
const EVERY: Duration = Duration::from_secs(180);
/// Least transcript lines for the first notes, and new lines for an update.
const FIRST_LINES: usize = 8;
const NEW_LINES: usize = 6;
const TICK: Duration = Duration::from_secs(5);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveNotes {
    pub meeting_id: String,
    pub updated_at: String,
    /// Transcript lines the notes were written from.
    pub lines: usize,
    /// A checked summary of the meeting so far (the summary schema).
    pub payload: serde_json::Value,
}

struct Run {
    stop: Arc<AtomicBool>,
    killer: Arc<Mutex<Option<Killer>>>,
}

#[derive(Default)]
struct Live {
    runs: HashMap<String, Run>,
    notes: HashMap<String, LiveNotes>,
}

fn live() -> &'static Mutex<Live> {
    static LIVE: OnceLock<Mutex<Live>> = OnceLock::new();
    LIVE.get_or_init(Default::default)
}

/// On by default where there's room for it next to live transcription.
pub fn default_on() -> bool {
    intel::total_ram() >= 16 * 1024 * 1024 * 1024
}

pub fn enabled(state: &AppState) -> bool {
    state
        .db()
        .ok()
        .and_then(|db| db.get_setting(SETTING).ok().flatten())
        .and_then(|v| v.as_bool())
        .unwrap_or_else(default_on)
}

/// The latest notes for a meeting, if any.
pub fn get(meeting_id: &str) -> Option<LiveNotes> {
    live().lock().ok()?.notes.get(meeting_id).cloned()
}

/// Drops a meeting's notes (its real summary is saved, or it was deleted).
pub fn clear(meeting_id: &str) {
    if let Ok(mut l) = live().lock() {
        l.notes.remove(meeting_id);
    }
}

/// Starts live notes for a recording, when on and Wisp AI is installed.
pub fn start(app: &AppHandle, meeting_id: &str) {
    let state = app.state::<AppState>();
    if !enabled(&state) || intel::engine_path().is_none() || !matches!(intel::active_model(&state), Ok(Some(_))) {
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    let killer = Arc::new(Mutex::new(None));
    if let Ok(mut l) = live().lock() {
        l.runs.insert(meeting_id.to_string(), Run { stop: stop.clone(), killer: killer.clone() });
        l.notes.remove(meeting_id);
    }
    let (app, meeting_id) = (app.clone(), meeting_id.to_string());
    let _ = std::thread::Builder::new().name("wisp-live-notes".into()).spawn(move || {
        if let Err(e) = run(&app, &meeting_id, &stop, &killer) {
            tracing::info!(error = %e, "live notes stopped");
        }
        if let Ok(mut l) = live().lock() {
            l.runs.remove(&meeting_id);
        }
    });
}

/// Stops live notes for a meeting (the recording stopped or was cancelled).
/// The last notes stay until the real summary replaces them.
pub fn stop(meeting_id: &str) {
    let Ok(mut l) = live().lock() else { return };
    if let Some(run) = l.runs.remove(meeting_id) {
        run.stop.store(true, Ordering::Relaxed);
        if let Some(k) = run.killer.lock().ok().and_then(|k| k.clone()) {
            k.kill();
        }
    }
}

/// Stops every run (on quit), so no engine outlives Wisp.
pub fn stop_all() {
    let ids: Vec<String> = live().lock().map(|l| l.runs.keys().cloned().collect()).unwrap_or_default();
    for id in ids {
        stop(&id);
    }
}

fn run(app: &AppHandle, meeting_id: &str, stop: &AtomicBool, killer: &Mutex<Option<Killer>>) -> AppResult<()> {
    let started = Instant::now();
    let mut last_run: Option<Instant> = None;
    let mut last_lines = 0usize;
    let mut proc: Option<EngineProcess> = None;
    let mut logged = false;
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(TICK);
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let due = match last_run {
            None => started.elapsed() >= FIRST_AFTER,
            Some(t) => t.elapsed() >= EVERY,
        };
        if !due {
            continue;
        }
        let state = app.state::<AppState>();
        if intel::waits_for_power(&state) {
            continue;
        }
        let (input, _) = intel::input(&state, meeting_id)?;
        let lines = input.lines.len();
        let enough = if last_run.is_none() { lines >= FIRST_LINES } else { lines >= last_lines + NEW_LINES };
        if !enough {
            continue;
        }
        last_run = Some(Instant::now());
        last_lines = lines;

        let model = intel::active_model(&state)?.ok_or_else(|| AppError::msg(intel::NO_MODEL))?;
        let plan = intel::plan_while_recording(&state, &model)?;
        if proc.is_none() {
            let engine = intel::engine_path().ok_or_else(|| AppError::msg(intel::NO_ENGINE))?;
            let p = EngineProcess::spawn(&engine, crate::models::store(&state).path(&model), plan.settings).map_err(AppError::msg)?;
            *killer.lock().map_err(|_| AppError::msg("live notes lock"))? = Some(p.killer());
            proc = Some(p);
        }
        let opts = Options {
            template: intel::default_template(&state),
            custom_focus: None,
            reader: crate::profile::reader(&state),
            language: intel::output_language(&state),
            ctx_size: plan.settings.ctx_size,
            max_output_tokens: plan.max_output_tokens,
            provider: "local".into(),
            model_id: model.id.clone(),
            background: intel::background(&state, meeting_id),
        };
        let took = Instant::now();
        let result = harness::summarize(proc.as_mut().expect("spawned above"), &input, &opts, &mut |_, _| {});
        if stop.load(Ordering::Relaxed) {
            break;
        }
        match result {
            Ok(notes) => {
                let payload = serde_json::to_value(&notes).map_err(|e| AppError::msg(e.to_string()))?;
                let n = LiveNotes { meeting_id: meeting_id.into(), updated_at: chrono::Utc::now().to_rfc3339(), lines, payload };
                if let Ok(mut l) = live().lock() {
                    l.notes.insert(meeting_id.into(), n);
                }
                let _ = app.emit(EVENT, meeting_id);
                if !logged {
                    logged = true;
                    if let Ok(db) = state.db() {
                        let _ = db.log_privacy_event(
                            "live_notes",
                            Some(meeting_id),
                            Some(&format!("live notes with {} on this computer during the recording; nothing left this device", model.name)),
                        );
                    }
                }
                tracing::info!(lines, secs = took.elapsed().as_secs(), "live notes updated");
            }
            Err(e) => {
                tracing::info!(error = %e, "live notes skipped this round");
            }
        }
        // Close the engine until the next update (minutes away): its memory
        // is worth more to the call meanwhile.
        if let Ok(mut k) = killer.lock() {
            *k = None;
        }
        proc = None;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn notes_are_kept_per_meeting_and_cleared() {
        super::live().lock().unwrap().notes.insert(
            "m1".into(),
            super::LiveNotes { meeting_id: "m1".into(), updated_at: String::new(), lines: 9, payload: serde_json::json!({}) },
        );
        assert_eq!(super::get("m1").map(|n| n.lines), Some(9));
        super::clear("m1");
        assert!(super::get("m1").is_none());
    }
}
