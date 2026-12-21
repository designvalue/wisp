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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingStatus {
    pub active: bool,
    pub meeting_id: Option<String>,
    pub paused: bool,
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

pub fn status(state: &AppState) -> AppResult<RecordingStatus> {
    Ok(status_of(state.active()?.as_ref()))
}

fn broadcast(app: &AppHandle, status: &RecordingStatus) {
    let _ = app.emit(EVENT_STATE, status);
    crate::tray::reflect_status(app, status);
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
fn start_track(state: &AppState, meeting_id: &str, source: Source, device_id: Option<String>) -> AppResult<Track> {
    let path = track_path(state, meeting_id, source);
    let recorder = match Recorder::start(RecorderConfig { source, device_id, output_path: Some(path.clone()), encrypt: true }) {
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
        if let Err(err) = state.db()?.set_meeting_calendar(&meeting.id, &e.title, &e.attendees) {
            tracing::warn!(error = %err, "calendar event not linked to the meeting");
        }
    }

    let mic = match start_track(&state, &meeting.id, Source::Microphone, input_device(&state)) {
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
        match start_track(&state, &meeting.id, Source::System, None) {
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
    *active = Some(ActiveRecording { meeting_id: meeting.id.clone(), tracks, started: Instant::now(), system_note });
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

/// Stops and keeps the recording. Returns the finished meeting.
pub fn stop(app: &AppHandle) -> AppResult<Meeting> {
    let state = app.state::<AppState>();
    let taken = state.active()?.take().ok_or_else(|| AppError::msg("No recording in progress"))?;
    let meeting_id = taken.meeting_id.clone();
    let started = taken.started;
    let mut duration_ms = 0i64;
    let mut mic_ok = false;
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
    if meeting.status == "completed" && crate::transcription::auto_enabled(&state) {
        // Queued for the background worker; never blocks stopping.
        if let Err(e) = crate::transcription::enqueue(app, &meeting.id, false) {
            tracing::warn!(error = %e, "could not queue transcription");
        }
    }
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(meeting)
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
    let recorder = Recorder::start(RecorderConfig { source, device_id, output_path: None, encrypt: false }).map_err(|e| {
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
