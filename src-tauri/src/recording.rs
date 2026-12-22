//! Recording lifecycle shared by IPC commands, the tray menu and the global
//! shortcut, so every entry point behaves identically (FR-05).
//!
//! A meeting records the microphone and, when enabled and available, system
//! playback (the other side of a call) as two separate, clock-aligned files
//! (FR-03.02/03.03). The microphone is required; system audio is best effort,
//! and when it can't be captured the reason is shown instead of failing.

use std::time::{Duration, Instant};

use chrono::Local;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use wisp_audio::{Levels, Recorder, RecorderConfig, Source};
use wisp_storage::{Meeting, NewRecording};

use crate::error::{AppError, AppResult};
use crate::state::{ActiveRecording, AppState, Track};

pub const EVENT_STATE: &str = "recording://state";
pub const EVENT_LEVEL: &str = "recording://level";
pub const EVENT_MIC_TEST_LEVEL: &str = "mic-test://level";
pub const EVENT_MEETINGS_CHANGED: &str = "meetings://changed";

pub const SETTING_INPUT_DEVICE: &str = "audio.inputDeviceId";
pub const SETTING_RETENTION_DAYS: &str = "audio.retentionDays";
pub const SETTING_CAPTURE_SYSTEM: &str = "audio.captureSystem";
/// FR-05.10: keep audio after a successful transcript (default) or delete it.
pub const SETTING_KEEP_AUDIO: &str = "audio.keepAfterTranscript";
/// Lower steady background noise in your microphone track after recording (default on).
pub const SETTING_REDUCE_NOISE: &str = "audio.reduceNoise";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingStatus {
    pub active: bool,
    pub meeting_id: Option<String>,
    pub paused: bool,
    /// Your microphone is muted: your side is recorded as silence.
    pub mic_muted: bool,
    /// The call app you're muted in, when Wisp follows its mute.
    pub muted_in_app: Option<String>,
    /// Why Wisp can't follow the call app's mute (no Accessibility access),
    /// so muting in the call app does not silence your side.
    pub mute_note: Option<String>,
    pub recorded_ms: u64,
    pub device_name: Option<String>,
    /// Unrecovered microphone problem (Wisp keeps retrying).
    pub device_error: Option<String>,
    /// The output being captured as system audio, when it is.
    pub system_device_name: Option<String>,
    /// Why system audio is not captured (or was lost), when it was wanted.
    pub system_note: Option<String>,
}

impl RecordingStatus {
    fn idle() -> Self {
        Self {
            active: false,
            meeting_id: None,
            paused: false,
            mic_muted: false,
            muted_in_app: None,
            mute_note: None,
            recorded_ms: 0,
            device_name: None,
            device_error: None,
            system_device_name: None,
            system_note: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LevelEvent {
    pub meeting_id: String,
    /// Microphone levels (kept flat for compatibility).
    #[serde(flatten)]
    pub levels: Levels,
    pub system: Option<Levels>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestLevelEvent {
    pub source: Source,
    #[serde(flatten)]
    pub levels: Levels,
}

fn status_of(active: Option<&ActiveRecording>) -> RecordingStatus {
    match active {
        None => RecordingStatus::idle(),
        Some(a) => {
            let l = a.mic().levels();
            let system = a.system();
            RecordingStatus {
                active: true,
                meeting_id: Some(a.meeting_id.clone()),
                paused: l.paused,
                mic_muted: a.mic().is_muted(),
                muted_in_app: a.muted_in_app.clone(),
                mute_note: a.mute_note.clone(),
                recorded_ms: l.recorded_ms,
                device_name: Some(a.mic().current_device_name()),
                device_error: a.mic().device_error(),
                system_device_name: system.map(|r| r.current_device_name()),
                system_note: system
                    .and_then(|r| r.device_error().map(|e| format!("System audio paused: {e}. Wisp will resume it when the output is back.")))
                    .or_else(|| a.system_note.clone()),
            }
        }
    }
}

/// Where this meeting's recording is (recorded ms, paused), while it lasts.
pub fn position(app: &AppHandle, meeting_id: &str) -> Option<(u64, bool)> {
    let state = app.state::<AppState>();
    let active = state.active().ok()?;
    let a = active.as_ref().filter(|a| a.meeting_id == meeting_id)?;
    let l = a.mic().levels();
    Some((l.recorded_ms, l.paused))
}

pub fn status(state: &AppState) -> AppResult<RecordingStatus> {
    Ok(status_of(state.active()?.as_ref()))
}

fn broadcast(app: &AppHandle, status: &RecordingStatus) {
    let _ = app.emit(EVENT_STATE, status);
    crate::tray::reflect_status(app, status);
    crate::widget::recording_changed(app, status.active);
}

fn default_title() -> String {
    format!("Meeting — {}", Local::now().format("%a %-d %b, %H:%M"))
}

fn input_device(state: &AppState) -> Option<String> {
    state
        .db()
        .ok()?
        .get_setting(SETTING_INPUT_DEVICE)
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(String::from))
}

pub fn capture_system_enabled(state: &AppState) -> bool {
    state
        .db()
        .ok()
        .and_then(|db| db.get_setting(SETTING_CAPTURE_SYSTEM).ok().flatten())
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

fn track_path(state: &AppState, meeting_id: &str, source: Source) -> std::path::PathBuf {
    state.recordings_dir().join(format!("{meeting_id}-{}.{}", source.channel(), wisp_crypto::SEALED_EXTENSION))
}

/// Starts one source into `<recordings>/<meeting>-<channel>.wav.enc` (encrypted) and adds its row.
/// `clock` is the meeting's start, shared by its tracks so they stay in step.
fn start_track(state: &AppState, meeting_id: &str, source: Source, device_id: Option<String>, clock: Instant) -> AppResult<Track> {
    let path = track_path(state, meeting_id, source);
    let config = RecorderConfig { source, device_id, output_path: Some(path.clone()), encrypt: true, clock: Some(clock) };
    let recorder = match Recorder::start(config) {
        Ok(r) => r,
        Err(e) => {
            let _ = std::fs::remove_file(&path);
            return Err(e.into());
        }
    };
    let info = recorder.info().clone();
    let rec = state.db()?.add_recording(&NewRecording {
        meeting_id: meeting_id.to_string(),
        channel: source.channel().into(),
        path: path.to_string_lossy().into_owned(),
        format: "wav".into(),
        sample_rate: info.sample_rate as i64,
        channels: 1,
        device_name: Some(info.device_name.clone()),
    })?;
    Ok(Track { recording_id: rec.id, recorder })
}

/// Starts a manual recording. Fails if one is already running.
pub fn start(app: &AppHandle, title: Option<String>) -> AppResult<Meeting> {
    start_from(app, title, wisp_storage::SOURCE_MANUAL)
}

/// `source`: `SOURCE_MANUAL` (button, tray, shortcut) or `SOURCE_AUTO` (FR-04 meeting detection).
pub fn start_from(app: &AppHandle, title: Option<String>, source: &str) -> AppResult<Meeting> {
    let state = app.state::<AppState>();
    stop_mic_test(&state);
    let mut active = state.active()?;
    if active.is_some() {
        return Err(AppError::msg("A recording is already in progress"));
    }
    crate::storage_guard::check_before_recording(&state)?;

    // The calendar event on now names the meeting (unless the user typed a
    // different title) and remembers who was invited, for naming speakers.
    let event = crate::calendar::event_for_recording(&state, title.as_deref());
    let title = title
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .or_else(|| event.as_ref().map(|e| e.title.clone()))
        .unwrap_or_else(default_title);
    let meeting = state.db()?.create_meeting(&title, source, "recording")?;
    // New recordings go to the space picked in the sidebar (My Space otherwise).
    {
        let db = state.db()?;
        let current = db.get_setting(crate::commands::CURRENT_SPACE).ok().flatten();
        if let Some(space) = db.valid_space(current.as_ref().and_then(|v| v.as_str()))? {
            db.move_meetings_to_space(std::slice::from_ref(&meeting.id), &space)?;
        }
    }
    if let Some(e) = &event {
        if let Err(err) = state.db()?.set_meeting_calendar(&meeting.id, &e.title, &e.attendees, e.agenda.as_deref()) {
            tracing::warn!(error = %err, "calendar event not linked to the meeting");
        }
    }

    // One clock for both tracks: the call track's device opens later than the
    // microphone's, and without a shared start it would run early, doubling
    // the sound on playback and hiding the echo from the echo canceller.
    let clock = Instant::now();
    let mic = match start_track(&state, &meeting.id, Source::Microphone, input_device(&state), clock) {
        Ok(t) => t,
        Err(e) => {
            // Nothing was captured; do not leave an empty meeting behind.
            let _ = state.db()?.delete_meeting(&meeting.id);
            return Err(e);
        }
    };
    let mic_name = mic.recorder.info().device_name.clone();
    let mut tracks = vec![mic];
    let mut system_note = None;
    if capture_system_enabled(&state) {
        match start_track(&state, &meeting.id, Source::System, None, clock) {
            Ok(t) => tracks.push(t),
            Err(e) => {
                tracing::warn!(error = %e, "system audio not captured; recording microphone only");
                system_note = Some(system_audio_hint(&e));
            }
        }
    }

    let db = state.db()?;
    db.log_privacy_event("recording_started", Some(&meeting.id), Some(&mic_name))?;
    if let Some(sys) = tracks.get(1) {
        db.log_privacy_event("system_audio_started", Some(&meeting.id), Some(&sys.recorder.info().device_name))?;
    }
    drop(db);

    let live_tracks: Vec<_> = tracks
        .iter()
        .map(|t| (t.recorder.source().channel().to_string(), track_path(&state, &meeting.id, t.recorder.source())))
        .collect();
    *active = Some(ActiveRecording {
        meeting_id: meeting.id.clone(),
        tracks,
        started: Instant::now(),
        system_note,
        muted_by_you: false,
        muted_in_app: None,
        mute_note: None,
    });
    let s = status_of(active.as_ref());
    drop(active);
    broadcast(app, &s);
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    crate::transcription::start_live(app, &meeting.id, live_tracks);
    // A stop that landed between releasing the lock and the live pass
    // registering would have missed it; stop it now in that case.
    if state.active().ok().and_then(|a| a.as_ref().map(|a| a.meeting_id.clone())).as_deref() != Some(meeting.id.as_str()) {
        crate::transcription::stop_live(app, &meeting.id);
    }
    crate::call_mute::spawn(app.clone(), meeting.id.clone());
    crate::call_names::spawn(app.clone(), meeting.id.clone());
    crate::notify::send(app, "Wisp is recording", &format!("“{}” — press ⌥R or use the menu bar to stop.", meeting.title));
    Ok(meeting)
}

/// Plain-language reason, with the fix, for missing system audio (FR-02.08).
pub fn system_audio_hint(e: &AppError) -> String {
    let msg = e.to_string();
    if msg.contains("denied") {
        if cfg!(target_os = "macos") {
            "Recording your microphone only: Wisp isn’t allowed to capture audio from other apps. Turn it on in System Settings → Privacy & Security → Screen & System Audio Recording.".into()
        } else {
            "Recording your microphone only: the system blocked capturing other apps’ audio.".into()
        }
    } else {
        format!("Recording your microphone only. {msg}")
    }
}

pub fn set_paused(app: &AppHandle, paused: bool) -> AppResult<RecordingStatus> {
    let state = app.state::<AppState>();
    let active = state.active()?;
    let a = active.as_ref().ok_or_else(|| AppError::msg("No recording in progress"))?;
    for t in &a.tracks {
        if paused {
            t.recorder.pause();
        } else {
            t.recorder.resume();
        }
    }
    state.db()?.set_meeting_status(&a.meeting_id, if paused { "paused" } else { "recording" })?;
    let s = status_of(active.as_ref());
    drop(active);
    broadcast(app, &s);
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(s)
}

/// A meeting with only your notes: nothing is recorded. Named after the
/// calendar event on now (which also remembers who was invited), else the
/// time, and put in the space picked in the sidebar.
pub fn create_notes_meeting(app: &AppHandle) -> AppResult<String> {
    let state = app.state::<AppState>();
    let event = crate::calendar::event_for_recording(&state, None);
    let title = event.as_ref().map(|e| e.title.clone()).unwrap_or_else(|| format!("Notes — {}", Local::now().format("%a %-d %b, %H:%M")));
    let db = state.db()?;
    let meeting = db.create_meeting(&title, wisp_storage::SOURCE_MANUAL, "recording")?;
    let current = db.get_setting(crate::commands::CURRENT_SPACE).ok().flatten();
    if let Some(space) = db.valid_space(current.as_ref().and_then(|v| v.as_str()))? {
        db.move_meetings_to_space(std::slice::from_ref(&meeting.id), &space)?;
    }
    if let Some(e) = &event {
        if let Err(err) = db.set_meeting_calendar(&meeting.id, &e.title, &e.attendees, e.agenda.as_deref()) {
            tracing::warn!(error = %err, "calendar event not linked to the notes");
        }
    }
    db.finish_meeting(&meeting.id, "completed", 0)?;
    drop(db);
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(meeting.id)
}

/// Mutes or unmutes your microphone: while muted, your side is recorded as
/// silence (the call keeps recording), so nothing you say is stored.
pub fn set_mic_muted(app: &AppHandle, muted: bool) -> AppResult<RecordingStatus> {
    let state = app.state::<AppState>();
    let mut active = state.active()?;
    let a = active.as_mut().ok_or_else(|| AppError::msg("No recording in progress"))?;
    a.muted_by_you = muted;
    a.mic().set_muted(a.muted_by_you || a.muted_in_app.is_some());
    let s = status_of(active.as_ref());
    drop(active);
    broadcast(app, &s);
    Ok(s)
}

/// Follows the call app's mute: `Some(app)` while it shows you muted.
pub fn set_app_muted(app: &AppHandle, muted_in: Option<String>) -> AppResult<()> {
    let state = app.state::<AppState>();
    let mut active = state.active()?;
    let a = active.as_mut().ok_or_else(|| AppError::msg("No recording in progress"))?;
    a.muted_in_app = muted_in;
    a.mic().set_muted(a.muted_by_you || a.muted_in_app.is_some());
    let meeting_id = a.meeting_id.clone();
    let what = match &a.muted_in_app {
        Some(name) => format!("muted in {name}: your side is recorded as silence"),
        None => "unmuted in the call app".to_string(),
    };
    let s = status_of(active.as_ref());
    drop(active);
    if let Ok(db) = state.db() {
        let _ = db.log_privacy_event("followed_call_mute", Some(&meeting_id), Some(&what));
    }
    broadcast(app, &s);
    Ok(())
}

/// Shows (or clears) why Wisp can't follow the call app's mute.
pub fn set_mute_note(app: &AppHandle, note: Option<String>) -> AppResult<()> {
    let state = app.state::<AppState>();
    let mut active = state.active()?;
    let a = active.as_mut().ok_or_else(|| AppError::msg("No recording in progress"))?;
    a.mute_note = note;
    let s = status_of(active.as_ref());
    drop(active);
    broadcast(app, &s);
    Ok(())
}

/// Stops and keeps the recording. Returns the finished meeting.
pub fn stop(app: &AppHandle) -> AppResult<Meeting> {
    let state = app.state::<AppState>();
    let taken = state.active()?.take().ok_or_else(|| AppError::msg("No recording in progress"))?;
    let meeting_id = taken.meeting_id.clone();
    let started = taken.started;
    let mut duration_ms = 0i64;
    let mut mic_ok = false;
    let mut call_ok = false;
    let mut mic_recording = None;
    let mut details = Vec::new();
    // Stop every track first (no lock held), then record the results.
    let results: Vec<_> = taken.tracks.into_iter().map(|t| (t.recording_id, t.recorder.source(), t.recorder.stop())).collect();
    // From here on the recording is over: clean up even if saving details fails.
    broadcast(app, &RecordingStatus::idle());
    crate::transcription::stop_live(app, &meeting_id);
    let db = state.db()?;
    let log = |what: &str, detail: &str| {
        if let Err(e) = db.log_privacy_event(what, Some(&meeting_id), Some(detail)) {
            tracing::warn!(error = %e, what, "could not write privacy log");
        }
    };
    for (recording_id, source, result) in results {
        match result {
            Ok(summary) => {
                if let Err(e) = db.finalize_recording(&recording_id, summary.duration_ms as i64, summary.bytes as i64) {
                    tracing::warn!(error = %e, "could not save recording length");
                }
                duration_ms = duration_ms.max(summary.duration_ms as i64);
                if source == Source::Microphone {
                    mic_ok = true;
                    mic_recording = Some(recording_id.clone());
                } else if summary.duration_ms > 0 {
                    call_ok = true;
                }
                details.push(format!(
                    "{}: {} ms, {} xruns, {} reconnects, {} ms padded",
                    source.channel(),
                    summary.duration_ms,
                    summary.xruns,
                    summary.reconnects,
                    summary.padded_ms
                ));
            }
            Err(e) => {
                tracing::error!(error = %e, channel = source.channel(), "recorder failed while stopping");
                log("recording_failed", &format!("{}: {e}", source.channel()));
            }
        }
    }
    log("recording_stopped", &details.join("; "));
    let meeting = if mic_ok {
        db.finish_meeting(&meeting_id, "completed", duration_ms)?
    } else {
        db.finish_meeting(&meeting_id, "failed", started.elapsed().as_millis() as i64)?
    };
    drop(db);
    if meeting.status == "completed" {
        crate::notify::send(app, "Recording saved", &format!("“{}” ({})", meeting.title, crate::storage_guard::duration_label(meeting.duration_ms)));
    } else {
        crate::notify::send(app, "Recording failed", "The microphone stopped working. Anything captured before that was kept.");
    }
    if meeting.status == "completed" {
        // Off this thread: clean the microphone track first (the call's echo
        // when both were recorded, steady noise when that's on), then queue
        // the transcript so it uses the clean track. Never blocks stopping.
        let app = app.clone();
        let meeting_id = meeting.id.clone();
        let options = wisp_audio::echo::CleanOptions { echo: call_ok, noise: reduce_noise(&state) };
        std::thread::spawn(move || {
            if let Some(recording_id) = mic_recording.filter(|_| options.echo || options.noise) {
                clean_microphone(&app, &meeting_id, &recording_id, options);
            }
            let state = app.state::<AppState>();
            if crate::transcription::auto_enabled(&state) {
                if let Err(e) = crate::transcription::enqueue(&app, &meeting_id, false) {
                    tracing::warn!(error = %e, "could not queue transcription");
                }
            }
        });
    }
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(meeting)
}

pub fn reduce_noise(state: &AppState) -> bool {
    state
        .db()
        .ok()
        .and_then(|db| db.get_setting(SETTING_REDUCE_NOISE).ok().flatten())
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

/// Cleans a meeting's microphone track: removes the call's echo using the
/// call track as the reference (FR-03.09) and lowers steady background noise
/// (FR-03.08). The clean track replaces the original; on any failure the
/// original is kept as it was.
fn clean_microphone(app: &AppHandle, meeting_id: &str, recording_id: &str, options: wisp_audio::echo::CleanOptions) {
    let state = app.state::<AppState>();
    let mic = track_path(&state, meeting_id, Source::Microphone);
    let call = track_path(&state, meeting_id, Source::System);
    let clean = mic.with_extension("clean.enc");
    let started = Instant::now();
    let call = options.echo.then_some(call.as_path());
    let result = wisp_audio::echo::clean_microphone(&mic, call, &clean, wisp_crypto::installed(), options);
    let report = match result {
        // The recording may have been deleted meanwhile; don't bring it back.
        Ok(r) if mic.exists() => match std::fs::rename(&clean, &mic) {
            Ok(()) => r,
            Err(e) => {
                tracing::warn!(error = %e, "could not replace the microphone track; keeping the original");
                let _ = std::fs::remove_file(&clean);
                return;
            }
        },
        Ok(_) => {
            let _ = std::fs::remove_file(&clean);
            return;
        }
        Err(e) => {
            tracing::warn!(error = %e, "cleaning the microphone track failed; keeping the original");
            let _ = std::fs::remove_file(&clean);
            return;
        }
    };
    let bytes = std::fs::metadata(&mic).map(|m| m.len() as i64).unwrap_or(report.bytes as i64);
    tracing::info!(
        meeting = %meeting_id,
        echo = options.echo,
        noise = options.noise,
        echo_reduction_db = ?report.reduction_db,
        secs = started.elapsed().as_secs_f32(),
        "cleaned the microphone track"
    );
    if let Ok(db) = state.db() {
        let _ = db.finalize_recording(recording_id, report.duration_ms as i64, bytes);
        let mut detail = match (options.echo, options.noise) {
            (true, true) => "call echo and background noise removed from the microphone track".to_string(),
            (true, false) => "call echo removed from the microphone track".to_string(),
            _ => "background noise lowered in the microphone track".to_string(),
        };
        if let (true, Some(db)) = (options.echo, report.reduction_db) {
            detail.push_str(&format!("; echo reduced by {db:.0} dB"));
        }
        let _ = db.log_privacy_event("microphone_cleaned", Some(meeting_id), Some(&detail));
    }
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
}

/// Stops and discards the recording and its meeting entirely.
pub fn cancel(app: &AppHandle) -> AppResult<()> {
    let state = app.state::<AppState>();
    let taken = state.active()?.take().ok_or_else(|| AppError::msg("No recording in progress"))?;
    let meeting_id = taken.meeting_id.clone();
    for t in taken.tracks {
        let _ = t.recorder.stop();
    }
    crate::transcription::stop_live(app, &meeting_id);
    let db = state.db()?;
    for path in db.delete_meeting(&meeting_id)? {
        let _ = std::fs::remove_file(path);
    }
    db.log_privacy_event("recording_cancelled", Some(&meeting_id), None)?;
    drop(db);
    broadcast(app, &RecordingStatus::idle());
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(())
}

pub fn toggle(app: &AppHandle) {
    let active = app.state::<AppState>().active().map(|a| a.is_some()).unwrap_or(false);
    let result = if active { stop(app).map(|_| ()) } else { start(app, None).map(|_| ()) };
    if let Err(e) = result {
        tracing::warn!(error = %e, "toggle recording failed");
        let _ = app.emit("app://error", e.to_string());
    }
}

// ---- microphone / system audio test ----------------------------------------

/// Meters one source without writing anything (FR-02.06: test separately).
pub fn start_audio_test(app: &AppHandle, source: Source, device_id: Option<String>) -> AppResult<wisp_audio::StreamInfo> {
    let state = app.state::<AppState>();
    if state.active()?.is_some() {
        return Err(AppError::msg("Stop the current recording before testing audio"));
    }
    stop_mic_test(&state);
    let device_id = if source == Source::Microphone { device_id.or_else(|| input_device(&state)) } else { None };
    let recorder = Recorder::start(RecorderConfig { source, device_id, output_path: None, encrypt: false, clock: None }).map_err(|e| {
        let e = AppError::from(e);
        if source == Source::System {
            AppError::msg(system_audio_hint(&e).replace("Recording your microphone only: ", "").replace("Recording your microphone only. ", ""))
        } else {
            e
        }
    })?;
    let info = recorder.info().clone();
    *state.mic_test.lock().map_err(|_| AppError::msg("lock poisoned"))? = Some(crate::state::MicTest { recorder });
    Ok(info)
}

pub fn stop_mic_test(state: &AppState) {
    if let Ok(mut t) = state.mic_test.lock() {
        if let Some(test) = t.take() {
            let _ = test.recorder.stop();
        }
    }
}

// ---- background tasks -------------------------------------------------------

/// Emits audio levels ~12 times a second while recording or testing, and the
/// recording state once a second (device changes, reconnects).
pub fn spawn_level_ticker(app: AppHandle) {
    std::thread::Builder::new()
        .name("wisp-levels".into())
        .spawn(move || {
            let mut last_status = Instant::now();
            let mut last_sent: Option<String> = None;
            loop {
                std::thread::sleep(Duration::from_millis(80));
                let state = app.state::<AppState>();
                if let Ok(active) = state.active() {
                    if let Some(a) = active.as_ref() {
                        let ev = LevelEvent {
                            meeting_id: a.meeting_id.clone(),
                            levels: a.mic().levels(),
                            system: a.system().map(|r| r.levels()),
                        };
                        let _ = app.emit(EVENT_LEVEL, ev);
                        if last_status.elapsed() >= Duration::from_secs(1) {
                            last_status = Instant::now();
                            let s = status_of(Some(a));
                            // Only re-broadcast when something a person would notice changed.
                            let key = format!("{:?}{:?}{:?}{:?}", s.device_name, s.device_error, s.system_device_name, s.system_note);
                            if last_sent.as_deref() != Some(&key) {
                                last_sent = Some(key);
                                drop(active);
                                broadcast(&app, &s);
                            }
                        }
                    } else {
                        last_sent = None;
                    }
                }
                let test = state.mic_test.lock();
                if let Ok(Some(t)) = test.as_deref() {
                    let _ = app.emit(EVENT_MIC_TEST_LEVEL, TestLevelEvent { source: t.recorder.source(), levels: t.recorder.levels() });
                }
                drop(test);
            }
        })
        .expect("spawn level ticker");
}

/// FR-03.14: meetings left mid-recording by a crash are finalized from what
/// reached disk (the file is flushed every second while recording).
pub fn recover_interrupted(state: &AppState) -> AppResult<usize> {
    let db = state.db()?;
    let stuck = db.interrupted_meetings()?;
    for m in &stuck {
        let mut duration_ms = 0i64;
        for r in db.recordings_for(&m.id)? {
            let (ms, bytes) = match wisp_crypto::open_wav(std::path::Path::new(&r.path)) {
                Ok(reader) => {
                    let spec = reader.spec();
                    let frames = reader.duration() as i64;
                    let bytes = std::fs::metadata(&r.path).map(|m| m.len() as i64).unwrap_or(0);
                    (frames * 1000 / spec.sample_rate.max(1) as i64, bytes)
                }
                Err(e) => {
                    tracing::warn!(path = %r.path, error = %e, "could not read interrupted recording");
                    (0, 0)
                }
            };
            db.finalize_recording(&r.id, ms, bytes)?;
            duration_ms = duration_ms.max(ms);
        }
        db.finish_meeting(&m.id, "recovered", duration_ms)?;
        db.log_privacy_event("recording_recovered", Some(&m.id), None)?;
    }
    Ok(stuck.len())
}

/// FR-05.08: delete audio older than the configured retention period.
/// Meeting notes, actions and metadata are kept.
pub fn apply_retention(state: &AppState) -> AppResult<usize> {
    let db = state.db()?;
    let Some(days) = db.get_setting(SETTING_RETENTION_DAYS)?.and_then(|v| v.as_i64()) else {
        return Ok(0); // keep forever
    };
    let cutoff = (chrono::Utc::now() - chrono::Duration::days(days)).to_rfc3339();
    let expired = db.expired_recordings(&cutoff)?;
    for r in &expired {
        match std::fs::remove_file(&r.path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                tracing::warn!(path = %r.path, error = %e, "retention: could not delete audio");
                continue;
            }
        }
        db.mark_audio_deleted(&r.id)?;
        db.log_privacy_event("audio_deleted_retention", Some(&r.meeting_id), Some(&format!("{days} days")))?;
    }
    Ok(expired.len())
}

/// FR-05.10: after a successful transcript, delete the meeting's audio when
/// the user chose not to keep it. The transcript, notes and actions stay.
pub fn delete_audio_if_not_kept(app: &AppHandle, meeting_id: &str) {
    let state = app.state::<AppState>();
    let Ok(db) = state.db() else { return };
    let keep = db.get_setting(SETTING_KEEP_AUDIO).ok().flatten().and_then(|v| v.as_bool()).unwrap_or(true);
    if keep {
        return;
    }
    if let Err(e) = delete_audio(&db, meeting_id, "audio_deleted_after_transcript") {
        tracing::warn!(error = %e, "could not delete audio after transcript");
    }
}

/// Deletes a meeting's audio files; the transcript, notes and actions stay.
/// Returns how many files were deleted.
pub fn delete_audio(db: &wisp_storage::Db, meeting_id: &str, event: &str) -> AppResult<usize> {
    let mut n = 0;
    for r in db.recordings_for(meeting_id)?.iter().filter(|r| r.retained) {
        match std::fs::remove_file(&r.path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                tracing::warn!(path = %r.path, error = %e, "could not delete audio");
                continue;
            }
        }
        db.mark_audio_deleted(&r.id)?;
        db.log_privacy_event(event, Some(meeting_id), Some(&r.channel))?;
        n += 1;
    }
    Ok(n)
}
