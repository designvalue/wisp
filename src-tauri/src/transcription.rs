//! Transcription (FR-06, FR-07.07, ML-01..12).
//!
//! **Final pass.** Jobs live in `processing_jobs`, so they survive restarts.
//! One thread runs them in order. Each job starts a speech-engine worker
//! process (`worker.rs`), transcribes every retained channel (microphone =
//! in the room, system = the call) with voice detection, estimates speakers
//! per channel, drops microphone lines that only echo the call, and replaces
//! the transcript atomically. A crashed worker is retried once.
//!
//! **Live pass** (FR-06.02). While recording, a separate worker transcribes
//! the newly flushed audio of each channel every few seconds and appends
//! provisional lines. The final pass replaces them after stop (FR-06.07).
//!
//! Inference only ever reads finished or flushed WAV data from disk, on other
//! threads and in another process, so it can never disturb capture.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use wisp_models::ModelSpec;
use wisp_storage::{Job, NewSegment, NewSpeaker};
use wisp_transcription::merge;

use crate::error::{AppError, AppResult};
use crate::recording::EVENT_MEETINGS_CHANGED;
use crate::state::AppState;
use crate::worker::{Killer, Worker, CRASHED};

pub const JOB_KIND: &str = "transcribe";
pub const EVENT_PROGRESS: &str = "transcription://progress";
pub const EVENT_DONE: &str = "transcription://done";
pub const EVENT_LIVE: &str = "transcription://live";
pub const SETTING_LANGUAGE: &str = "transcription.language";
pub const SETTING_AUTO: &str = "transcription.auto";
pub const SETTING_LIVE: &str = "transcription.live";
pub const SETTING_SPEAKERS: &str = "transcription.speakers";
/// Remember the voices of people the user names and recognise them in later
/// meetings (ADR 0014). On unless turned off in Settings → Privacy.
pub const SETTING_RECOGNIZE_VOICES: &str = "speakers.recognizeVoices";

/// Shown when the transcript was corrected while a run that was not allowed
/// to replace corrections was working.
pub const KEPT_EDITS: &str =
    "Kept your corrections: this transcript was edited while Wisp was working. Use Redo to replace it with a new one.";
pub const NO_MODEL: &str = "No speech model is installed yet. Download one in Settings → AI Models.";
const LIVE_REVISION_PREFIX: &str = "live:";

/// Stops the engine process of the running job.
type KillFn = Arc<dyn Fn() + Send + Sync>;

struct Running {
    meeting_id: String,
    kind: String,
    model_id: String,
    cancel: Arc<AtomicBool>,
    killer: Option<KillFn>,
}

struct Live {
    meeting_id: String,
    stop: Arc<AtomicBool>,
    killer: Arc<Mutex<Option<Killer>>>,
}

pub struct Queue {
    wake: Mutex<Sender<()>>,
    running: Mutex<Option<Running>>,
    live: Mutex<Option<Live>>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub meeting_id: String,
    pub job_id: String,
    /// "loading" | "transcribing" | "speakers" | "saving"
    pub stage: &'static str,
    /// Overall progress of the job, 0–100.
    pub percent: i32,
    /// Which channel is being processed ("microphone" / "system").
    pub channel: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoneEvent {
    pub meeting_id: String,
    pub job: Job,
    pub segments: usize,
}

/// Starts the worker thread and re-queues jobs a crash left running.
pub fn init(app: &AppHandle) -> AppResult<()> {
    let (tx, rx) = channel();
    app.manage(Queue { wake: Mutex::new(tx), running: Mutex::new(None), live: Mutex::new(None) });
    let state = app.state::<AppState>();
    let db = state.db()?;
    let requeued = db.requeue_running_jobs()?;
    if requeued > 0 {
        tracing::warn!(count = requeued, "re-queued interrupted transcription jobs");
    }
    drop(db);
    let handle = app.clone();
    std::thread::Builder::new()
        .name("wisp-transcription".into())
        .spawn(move || worker_loop(handle, rx))
        .map_err(|e| AppError::msg(format!("could not start transcription worker: {e}")))?;
    wake(app);
    Ok(())
}

pub fn wake(app: &AppHandle) {
    if let Some(w) = app.try_state::<Queue>() {
        if let Ok(tx) = w.wake.lock() {
            let _ = tx.send(());
        }
    }
}

fn bool_setting(state: &AppState, key: &str, default: bool) -> bool {
    state
        .db()
        .ok()
        .and_then(|db| db.get_setting(key).ok().flatten())
        .and_then(|v| v.as_bool())
        .unwrap_or(default)
}

pub fn auto_enabled(state: &AppState) -> bool {
    bool_setting(state, SETTING_AUTO, true)
}

/// Live transcription is on by default where there is memory to spare.
pub fn live_default() -> bool {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    sys.total_memory() >= 15 * 1024 * 1024 * 1024
}

pub fn live_enabled(state: &AppState) -> bool {
    bool_setting(state, SETTING_LIVE, live_default())
}

/// Queues a meeting for transcription (deduplicated) and wakes the worker.
/// `replace_edits`: the user confirmed replacing their corrections.
pub fn enqueue(app: &AppHandle, meeting_id: &str, replace_edits: bool) -> AppResult<Job> {
    let job = app.state::<AppState>().db()?.enqueue_job(meeting_id, JOB_KIND, replace_edits)?;
    wake(app);
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(job)
}

/// Cancels a queued or running transcription for a meeting.
/// Cancels a meeting's transcription.
pub fn cancel(app: &AppHandle, meeting_id: &str) -> AppResult<()> {
    cancel_kind(app, meeting_id, JOB_KIND)
}

/// Cancels a meeting's queued or running job of `kind`.
pub fn cancel_kind(app: &AppHandle, meeting_id: &str, kind: &str) -> AppResult<()> {
    if let Some(w) = app.try_state::<Queue>() {
        if let Ok(r) = w.running.lock() {
            if let Some(r) = r.as_ref().filter(|r| r.meeting_id == meeting_id && r.kind == kind) {
                r.cancel.store(true, Ordering::Relaxed);
                if let Some(k) = &r.killer {
                    k();
                }
                return Ok(());
            }
        }
    }
    let state = app.state::<AppState>();
    let db = state.db()?;
    if let Some(job) = db.latest_job(meeting_id, kind)? {
        if job.status == "queued" {
            db.set_job_status(&job.id, "cancelled", None)?;
        }
    }
    drop(db);
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(())
}

pub fn is_running_with(app: &AppHandle, model_id: &str) -> bool {
    app.try_state::<Queue>()
        .and_then(|w| w.running.lock().ok().map(|r| r.as_ref().is_some_and(|r| r.model_id == model_id)))
        .unwrap_or(false)
}

/// Models a job needs; `None` speech model means transcription can't run.
struct Models {
    speech: ModelSpec,
    speech_path: PathBuf,
    vad: Option<PathBuf>,
    diarization: Option<(PathBuf, PathBuf)>,
}

fn models_for(state: &AppState) -> AppResult<Models> {
    let speech = crate::models::active_speech_model(state)?.ok_or_else(|| AppError::msg(NO_MODEL))?;
    let store = crate::models::store(state);
    let speech_path = store.path(&speech);
    let vad = wisp_models::installed_of_kind(&store, "vad").map(|m| store.path(&m));
    let diarization = match (
        wisp_models::installed_of_kind(&store, "segmentation"),
        wisp_models::installed_of_kind(&store, "embedding"),
    ) {
        (Some(s), Some(e)) if bool_setting(state, SETTING_SPEAKERS, true) => Some((store.path(&s), store.path(&e))),
        _ => None,
    };
    Ok(Models { speech, speech_path, vad, diarization })
}

fn language_hint(state: &AppState) -> Option<String> {
    state
        .db()
        .ok()?
        .get_setting(SETTING_LANGUAGE)
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(String::from))
        .filter(|l| !l.is_empty() && l != "auto")
}

// ---- final pass --------------------------------------------------------------

/// One heavy job at a time, so only one model is in memory: transcripts
/// first, then summaries when allowed (not while recording; on battery only
/// if the user wants). Wakes on demand and every minute to re-check power.
fn worker_loop(app: AppHandle, rx: Receiver<()>) {
    loop {
        loop {
            let state = app.state::<AppState>();
            let claimed = state.db().and_then(|db| {
                if let Some(job) = db.claim_next_job(JOB_KIND)? {
                    return Ok(Some(job));
                }
                drop(db);
                let deferral = crate::intelligence::deferral(&app);
                let db = state.db()?;
                if let Some(job) = db.claim_next_job_where(crate::intelligence::JOB_KIND, |j| crate::intelligence::may_start(j, deferral))? {
                    return Ok(Some(job));
                }
                // Translations wait like summaries (same model, same rules).
                if let Some(job) = db.claim_next_job_where(crate::translation::JOB_KIND, |j| crate::intelligence::may_start(j, deferral))? {
                    return Ok(Some(job));
                }
                // Memory suggestions: same model and waits again.
                if let Some(job) = db.claim_next_job_where(crate::memory::JOB_KIND, |j| crate::intelligence::may_start(j, deferral))? {
                    return Ok(Some(job));
                }
                // Search indexing last: small, and only waits for recordings.
                Ok(db.claim_next_job_where(crate::knowledge::JOB_KIND, |_| crate::knowledge::may_start(deferral))?)
            });
            let next = match claimed {
                Ok(next) => next,
                Err(e) => {
                    tracing::error!(error = %e, "could not read the job queue");
                    None
                }
            };
            let Some(job) = next else { break };
            run_job(&app, job);
        }
        match rx.recv_timeout(Duration::from_secs(60)) {
            Ok(()) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn set_running(app: &AppHandle, value: Option<Running>) {
    if let Some(w) = app.try_state::<Queue>() {
        if let Ok(mut r) = w.running.lock() {
            *r = value;
        }
    }
}

/// Updates the running job (model in use, worker to kill on cancel).
fn update_running(app: &AppHandle, f: impl FnOnce(&mut Running)) {
    if let Some(w) = app.try_state::<Queue>() {
        if let Ok(mut r) = w.running.lock() {
            if let Some(r) = r.as_mut() {
                f(r);
            }
        }
    }
}

fn track_worker(app: &AppHandle, worker: &Worker, cancel: &AtomicBool) -> AppResult<()> {
    let killer = worker.killer();
    let k = killer.clone();
    update_running(app, |r| r.killer = Some(Arc::new(move || k.kill())));
    // A cancel that arrived while the worker was starting.
    if cancel.load(Ordering::Relaxed) {
        killer.kill();
        return Err(AppError::msg("cancelled"));
    }
    Ok(())
}

/// Set on quit: an interrupted job goes back to the queue instead of failing.
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

/// Kills every speech-engine process (on quit), so none outlives Wisp. The
/// unfinished job is queued again and resumes at the next launch.
pub fn shutdown(app: &AppHandle) {
    SHUTTING_DOWN.store(true, Ordering::Relaxed);
    crate::live_notes::stop_all();
    if let Some(w) = app.try_state::<Queue>() {
        if let Ok(r) = w.running.lock() {
            if let Some(r) = r.as_ref() {
                if let Some(k) = &r.killer {
                    k();
                }
            }
        }
        if let Ok(mut l) = w.live.lock() {
            if let Some(live) = l.take() {
                live.stop.store(true, Ordering::Relaxed);
                if let Some(k) = live.killer.lock().ok().and_then(|k| k.clone()) {
                    k.kill();
                }
            }
        }
    }
}

/// Indexes a meeting for search by meaning. Quiet: no notification, no
/// "done" event (search listens for `search://indexed`).
fn run_index_job(app: &AppHandle, job: Job) {
    let state = app.state::<AppState>();
    let cancel = Arc::new(AtomicBool::new(false));
    set_running(
        app,
        Some(Running {
            meeting_id: job.meeting_id.clone(),
            kind: job.kind.clone(),
            model_id: crate::knowledge::search_model(&state).map(|(m, _)| m.id).unwrap_or_default(),
            cancel: cancel.clone(),
            killer: None,
        }),
    );
    let set_killer = |k: KillFn| update_running(app, |r| r.killer = Some(k.clone()));
    let outcome = crate::knowledge::run_job(app, &job, &set_killer);
    set_running(app, None);
    let (status, error) = match outcome {
        Ok(n) => {
            if n > 0 {
                tracing::info!(meeting = %job.meeting_id, passages = n, "indexed for search by meaning");
            }
            ("succeeded", None)
        }
        Err(_) if SHUTTING_DOWN.load(Ordering::Relaxed) => ("queued", None),
        Err(_) if cancel.load(Ordering::Relaxed) => ("cancelled", None),
        Err(e) => {
            tracing::warn!(meeting = %job.meeting_id, error = %e, "search indexing failed");
            ("failed", Some(e.to_string()))
        }
    };
    let saved = state.db().and_then(|db| Ok(db.set_job_status(&job.id, status, error.as_deref())?));
    if let Err(e) = saved {
        tracing::error!(error = %e, "could not record indexing result");
    }
}

fn run_job(app: &AppHandle, job: Job) {
    if job.kind == crate::knowledge::JOB_KIND {
        return run_index_job(app, job);
    }
    let state = app.state::<AppState>();
    let cancel = Arc::new(AtomicBool::new(false));
    // Registered at once, so a cancel right after the claim is never lost.
    set_running(
        app,
        Some(Running {
            meeting_id: job.meeting_id.clone(),
            kind: job.kind.clone(),
            model_id: String::new(),
            cancel: cancel.clone(),
            killer: None,
        }),
    );
    let summary = job.kind == crate::intelligence::JOB_KIND;
    let translate = job.kind == crate::translation::JOB_KIND;
    let memory = job.kind == crate::memory::JOB_KIND;
    let outcome = if summary || translate || memory {
        if let Ok(Some(m)) = crate::intelligence::active_model(&state) {
            update_running(app, |r| r.model_id = m.id.clone());
        }
        let set_killer = |k: KillFn| update_running(app, |r| r.killer = Some(k.clone()));
        if summary {
            crate::intelligence::run_job(app, &job, cancel.clone(), &set_killer)
        } else if memory {
            crate::memory::run_job(app, &job, cancel.clone(), &set_killer)
        } else {
            crate::translation::run_job(app, &job, cancel.clone(), &set_killer)
        }
    } else {
        transcribe_job(app, &job, cancel.clone())
    };
    set_running(app, None);
    let crashed = |e: &AppError| {
        let m = e.to_string();
        m == CRASHED || m == wisp_llm::client::CRASHED
    };
    let (status, error, segments) = match outcome {
        Ok(n) => ("succeeded", None, n),
        Err(_) if SHUTTING_DOWN.load(Ordering::Relaxed) => ("queued", None, 0),
        Err(_) if cancel.load(Ordering::Relaxed) => ("cancelled", None, 0),
        Err(e) if crashed(&e) && job.attempts < 2 => {
            // A worker crash may be transient (memory pressure): retry once.
            tracing::warn!(meeting = %job.meeting_id, "speech engine crashed; retrying");
            ("queued", None, 0)
        }
        Err(e) => {
            tracing::warn!(meeting = %job.meeting_id, kind = %job.kind, error = %e, "job failed");
            ("failed", Some(e.to_string()), 0)
        }
    };
    let finished = state.db().and_then(|db| {
        db.set_job_status(&job.id, status, error.as_deref())?;
        Ok(db.get_job(&job.id)?)
    });
    match finished {
        Ok(job) if job.status != "queued" => {
            let title = state.db().ok().and_then(|db| db.get_meeting(&job.meeting_id).ok()).map(|m| m.title).unwrap_or_default();
            match (job.status.as_str(), summary) {
                // Memory suggestions are quiet: they wait on the Memory page.
                (_, _) if memory => crate::memory::changed(app),
                ("succeeded", _) if translate => {
                    crate::notify::send(app, "Translation ready", &format!("“{title}”"));
                    crate::knowledge::touch(app, &job.meeting_id);
                }
                ("failed", _) if translate => crate::notify::send(app, "Translation failed", &format!("“{title}”: {}", job.error.clone().unwrap_or_default())),
                ("succeeded", false) => {
                    crate::notify::send(app, "Transcript ready", &format!("“{title}”"));
                    crate::intelligence::after_transcript(app, &job.meeting_id);
                    crate::knowledge::touch(app, &job.meeting_id);
                }
                ("succeeded", true) => {
                    crate::notify::send(app, "Summary ready", &format!("“{title}” — review the suggested actions."));
                    crate::translation::after_summary(app, &job.meeting_id);
                    crate::memory::after_summary(app, &job.meeting_id);
                    crate::knowledge::touch(app, &job.meeting_id);
                }
                ("failed", false) => crate::notify::send(app, "Transcription failed", &format!("“{title}”: {}", job.error.clone().unwrap_or_default())),
                ("failed", true) => crate::notify::send(app, "Summary failed", &format!("“{title}”: {}", job.error.clone().unwrap_or_default())),
                _ => {}
            }
            let _ = app.emit(EVENT_DONE, DoneEvent { meeting_id: job.meeting_id.clone(), job, segments });
        }
        Ok(_) => {}
        Err(e) => tracing::error!(error = %e, "could not record transcription result"),
    }
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
}

fn transcribe_job(app: &AppHandle, job: &Job, cancel: Arc<AtomicBool>) -> AppResult<usize> {
    let state = app.state::<AppState>();
    let emit = |stage: &'static str, percent: i32, channel: Option<&str>| {
        let _ = app.emit(
            EVENT_PROGRESS,
            ProgressEvent {
                meeting_id: job.meeting_id.clone(),
                job_id: job.id.clone(),
                stage,
                percent: percent.clamp(0, 100),
                channel: channel.map(String::from),
            },
        );
    };

    let models = models_for(&state)?;
    update_running(app, |r| r.model_id = models.speech.id.clone());
    let recordings: Vec<_> = {
        let db = state.db()?;
        let mut r: Vec<_> = db
            .recordings_for(&job.meeting_id)?
            .into_iter()
            .filter(|r| r.retained && Path::new(&r.path).exists())
            .collect();
        // Microphone first, then the call.
        r.sort_by_key(|r| (r.channel != "microphone", r.created_at.clone()));
        r
    };
    if recordings.is_empty() {
        return Err(AppError::msg("This meeting has no saved audio to transcribe."));
    }
    let language = language_hint(&state);

    emit("loading", 0, None);
    let started = Instant::now();
    let mut worker = Worker::spawn()?;
    track_worker(app, &worker, &cancel)?;

    // Progress budget: transcription 70 %, speakers 25 % (split per channel).
    let n = recordings.len() as i32;
    let speech_share = if models.diarization.is_some() { 70 } else { 95 };
    let mut speakers: Vec<NewSpeaker> = Vec::new();
    let mut segments: Vec<NewSegment> = Vec::new();
    let mut languages: Vec<String> = Vec::new();

    for (i, rec) in recordings.iter().enumerate() {
        let i = i as i32;
        let channel = rec.channel.clone();
        let base = i * speech_share / n;
        let last = Arc::new(Mutex::new(Instant::now() - Duration::from_secs(1)));
        let emit_progress = {
            let app = app.clone();
            let (meeting_id, job_id, channel) = (job.meeting_id.clone(), job.id.clone(), channel.clone());
            move |stage: &'static str, percent: i32| {
                let mut l = last.lock().unwrap_or_else(|e| e.into_inner());
                if l.elapsed() >= Duration::from_millis(250) || percent >= 100 {
                    *l = Instant::now();
                    let _ = app.emit(
                        EVENT_PROGRESS,
                        ProgressEvent { meeting_id: meeting_id.clone(), job_id: job_id.clone(), stage, percent, channel: Some(channel.clone()) },
                    );
                }
            }
        };
        let p = emit_progress.clone();
        let transcript = worker.transcribe(
            models.speech_path.clone(),
            PathBuf::from(&rec.path),
            (0, None),
            wisp_transcription::Options { language: language.clone(), vad_model: models.vad.clone(), ..Default::default() },
            move |pct| p("transcribing", base + pct * speech_share / n / 100),
        )?;
        if cancel.load(Ordering::Relaxed) {
            return Err(AppError::msg("cancelled"));
        }
        if let Some(l) = &transcript.language {
            languages.push(l.clone());
        }

        let diarization = match &models.diarization {
            Some((seg, emb)) if !transcript.segments.is_empty() => {
                let base = speech_share + i * 25 / n;
                let p = emit_progress.clone();
                match worker.diarize(seg.clone(), emb.clone(), PathBuf::from(&rec.path), None, move |pct| {
                    p("speakers", base + pct * 25 / n / 100)
                }) {
                    Ok(t) => t,
                    // Speaker labels are an enhancement: keep the transcript without them.
                    Err(e) if !cancel.load(Ordering::Relaxed) => {
                        tracing::warn!(error = %e, channel, "speaker detection failed");
                        if e.to_string() == CRASHED {
                            worker = Worker::spawn()?;
                            track_worker(app, &worker, &cancel)?;
                        }
                        Default::default()
                    }
                    Err(e) => return Err(e),
                }
            }
            _ => Default::default(),
        };
        let wisp_transcription::diarize::Diarization { turns, voices } = diarization;
        if cancel.load(Ordering::Relaxed) {
            return Err(AppError::msg("cancelled"));
        }
        for t in &turns {
            let key = format!("{channel}-{}", t.speaker);
            if !speakers.iter().any(|s| s.key == key) {
                let voice = voices.iter().find(|v| v.speaker == t.speaker).map(|v| v.embedding.clone());
                speakers.push(NewSpeaker { key, channel: channel.clone(), voice });
            }
        }
        for s in &transcript.segments {
            let start_ms = merge::refine_start(s.start_ms, s.end_ms, &turns);
            let who = merge::attribute(start_ms, s.end_ms, &turns);
            segments.push(NewSegment {
                channel: channel.clone(),
                start_ms,
                end_ms: s.end_ms,
                language: transcript.language.clone(),
                text: s.text.clone(),
                confidence: Some(s.confidence as f64),
                speaker: who.speaker.map(|n| format!("{channel}-{n}")),
                overlap: who.overlap,
            });
        }
    }
    drop(worker); // the worker process exits and frees its memory now (FR-07.15)

    // Without headphones the microphone also hears the call: keep the clean
    // call copy and drop the echo (FR-03.09).
    let system: Vec<(i64, i64, String)> =
        segments.iter().filter(|s| s.channel == "system").map(|s| (s.start_ms, s.end_ms, s.text.clone())).collect();
    let before = segments.len();
    if !system.is_empty() {
        let refs: Vec<(i64, i64, &str)> = system.iter().map(|(a, b, t)| (*a, *b, t.as_str())).collect();
        segments.retain(|s| s.channel != "microphone" || !merge::is_echo(s.start_ms, s.end_ms, &s.text, &refs));
    }
    let echoes = before - segments.len();
    segments.sort_by_key(|s| s.start_ms);
    let folded = fold_small_speakers(&mut speakers, &mut segments);

    emit("saving", 98, None);
    let revision = format!("{}@{}", models.speech.id, &models.speech.revision[..12]);
    let recognize = bool_setting(&state, SETTING_RECOGNIZE_VOICES, true);
    let db = state.db()?;
    // Corrections made while this run was working are never silently lost.
    if !job.replace_edits && db.transcript_has_user_changes(&job.meeting_id)? {
        return Err(AppError::msg(KEPT_EDITS));
    }
    let saved = db.replace_transcript(&job.meeting_id, &speakers, &segments, &revision)?;
    // Name the speakers whose voices the user named before (ADR 0014).
    let recognized = if recognize { db.recognize_speakers(&job.meeting_id)? } else { 0 };
    // Then the call's speakers the call app showed talking.
    let from_call = db.name_speakers_from_call(&job.meeting_id).unwrap_or_else(|e| {
        tracing::warn!(error = %e, "naming speakers from the call app failed");
        0
    });
    let speaker_count = db.speakers(&job.meeting_id)?.len();
    languages.dedup();
    db.log_privacy_event(
        "transcribed_locally",
        Some(&job.meeting_id),
        Some(&format!(
            "{saved} segments, {speaker_count} speakers ({recognized} recognised by voice, {from_call} named from the call app, {folded} small ones folded in), {echoes} echo lines removed, {} channel(s), with {} in {:.1}s; language {}",
            recordings.len(),
            models.speech.name,
            started.elapsed().as_secs_f32(),
            if languages.is_empty() { "unknown".into() } else { languages.join("+") }
        )),
    )?;
    drop(db);
    if saved > 0 {
        // Never delete the only copy when nothing was transcribed.
        crate::recording::delete_audio_if_not_kept(app, &job.meeting_id);
    }
    tracing::info!(meeting = %job.meeting_id, segments = saved, speakers = speaker_count, echoes, secs = started.elapsed().as_secs_f32(), "transcribed");
    Ok(saved)
}

// ---- live pass ---------------------------------------------------------------

/// How often live transcription looks for new audio, and the least new audio
/// worth decoding.
const LIVE_TICK: Duration = Duration::from_secs(4);
const LIVE_MIN_NEW_MS: i64 = 12_000;
/// The tail of each window is decoded again next time, so words cut at the
/// window edge are not lost or split.
const LIVE_HOLDBACK_MS: i64 = 2_000;
/// A window this long is committed whole even without a clean break.
const LIVE_MAX_WINDOW_MS: i64 = 30_000;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveEvent {
    pub meeting_id: String,
    pub segments: usize,
}

/// Starts live transcription for a recording, when enabled and a model is installed.
pub fn start_live(app: &AppHandle, meeting_id: &str, tracks: Vec<(String, PathBuf)>) {
    let state = app.state::<AppState>();
    if !live_enabled(&state) {
        return;
    }
    let models = match models_for(&state) {
        Ok(m) => m,
        Err(_) => return, // no model yet: the recording is transcribed later
    };
    let stop = Arc::new(AtomicBool::new(false));
    let killer = Arc::new(Mutex::new(None));
    if let Some(w) = app.try_state::<Queue>() {
        if let Ok(mut l) = w.live.lock() {
            *l = Some(Live { meeting_id: meeting_id.to_string(), stop: stop.clone(), killer: killer.clone() });
        }
    }
    // Notes from the live transcript, every few minutes (when on).
    crate::live_notes::start(app, meeting_id);
    let app = app.clone();
    let meeting_id = meeting_id.to_string();
    let language = language_hint(&state);
    let _ = std::thread::Builder::new().name("wisp-live".into()).spawn(move || {
        if let Err(e) = live_loop(&app, &meeting_id, tracks, models, language, stop, killer) {
            tracing::warn!(error = %e, "live transcription stopped");
        }
    });
}

/// Stops live transcription for a meeting (on stop/cancel of the recording).
pub fn stop_live(app: &AppHandle, meeting_id: &str) {
    crate::live_notes::stop(meeting_id);
    if let Some(w) = app.try_state::<Queue>() {
        if let Ok(mut l) = w.live.lock() {
            if l.as_ref().is_some_and(|l| l.meeting_id == meeting_id) {
                let live = l.take().expect("checked");
                live.stop.store(true, Ordering::Relaxed);
                if let Some(k) = live.killer.lock().ok().and_then(|k| k.clone()) {
                    k.kill();
                }
            }
        }
    }
}

fn live_loop(
    app: &AppHandle,
    meeting_id: &str,
    tracks: Vec<(String, PathBuf)>,
    models: Models,
    language: Option<String>,
    stop: Arc<AtomicBool>,
    killer: Arc<Mutex<Option<Killer>>>,
) -> AppResult<()> {
    let mut worker: Option<Worker> = None;
    let mut cursors: HashMap<String, i64> = tracks.iter().map(|(c, _)| (c.clone(), 0)).collect();
    let revision = format!("{LIVE_REVISION_PREFIX}{}", models.speech.id);
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(LIVE_TICK);
        for (channel, path) in &tracks {
            if stop.load(Ordering::Relaxed) {
                return Ok(());
            }
            let Ok(available) = wisp_transcription::audio_duration_ms(path) else { continue };
            let from = cursors[channel];
            let end = available - 300; // leave the last flushed moment alone
            if end - from < LIVE_MIN_NEW_MS {
                continue;
            }
            if worker.is_none() {
                let w = Worker::spawn()?;
                *killer.lock().map_err(|_| AppError::msg("lock poisoned"))? = Some(w.killer());
                worker = Some(w);
            }
            let w = worker.as_mut().expect("spawned");
            let transcript = match w.transcribe(
                models.speech_path.clone(),
                path.clone(),
                (from, Some(end)),
                wisp_transcription::Options { language: language.clone(), vad_model: models.vad.clone(), ..Default::default() },
                |_| {},
            ) {
                Ok(t) => t,
                Err(e) if stop.load(Ordering::Relaxed) => return Err(e),
                Err(e) => {
                    // A crashed worker is restarted on the next tick; capture is unaffected.
                    tracing::warn!(error = %e, "live transcription chunk failed");
                    worker = None;
                    continue;
                }
            };
            let (keep, next) = live_commit(&transcript.segments, from, end);
            cursors.insert(channel.clone(), next);
            if keep.is_empty() || stop.load(Ordering::Relaxed) {
                continue;
            }
            let segs: Vec<NewSegment> = keep
                .iter()
                .map(|s| NewSegment {
                    channel: channel.clone(),
                    start_ms: s.start_ms,
                    end_ms: s.end_ms,
                    language: transcript.language.clone(),
                    text: s.text.clone(),
                    confidence: Some(s.confidence as f64),
                    speaker: None,
                    overlap: false,
                })
                .collect();
            let state = app.state::<AppState>();
            state.db()?.append_segments(meeting_id, &segs, &revision)?;
            let _ = app.emit(EVENT_LIVE, LiveEvent { meeting_id: meeting_id.to_string(), segments: segs.len() });
        }
    }
    Ok(())
}

/// Which segments of a live window to keep, and where the next window starts.
/// Segments ending in the held-back tail are decoded again with more context.
pub fn live_commit(segments: &[wisp_transcription::Segment], from: i64, end: i64) -> (Vec<wisp_transcription::Segment>, i64) {
    let cutoff = end - LIVE_HOLDBACK_MS;
    let keep: Vec<_> = segments.iter().filter(|s| s.end_ms <= cutoff).cloned().collect();
    if let Some(last) = keep.last() {
        return (keep.clone(), last.end_ms.max(from));
    }
    if segments.is_empty() {
        // Silence: move on, keeping the tail in case speech starts there.
        return (vec![], cutoff.max(from));
    }
    if end - from >= LIVE_MAX_WINDOW_MS {
        return (segments.to_vec(), end);
    }
    (vec![], from)
}

/// A speaker with this many lines or fewer is folded into a main voice.
const SMALL_SPEAKER_LINES: usize = 3;

/// Folds speakers with only a few lines into the closest main voice on the
/// same channel: the most similar voiceprint, or else the speaker of the
/// nearest line. Such speakers are mostly fragments (a cough, a short
/// reply, crosstalk) that speaker detection couldn't place; the user can
/// still split them off by renaming or merging. Returns how many were folded.
fn fold_small_speakers(speakers: &mut Vec<NewSpeaker>, segments: &mut [NewSegment]) -> usize {
    let lines = |key: &str, segments: &[NewSegment]| segments.iter().filter(|s| s.speaker.as_deref() == Some(key)).count();
    let counts: Vec<usize> = speakers.iter().map(|sp| lines(&sp.key, segments)).collect();
    let mut moves: Vec<(String, String)> = Vec::new();
    for (i, small) in speakers.iter().enumerate() {
        if counts[i] == 0 || counts[i] > SMALL_SPEAKER_LINES {
            continue;
        }
        let main: Vec<&NewSpeaker> = speakers
            .iter()
            .enumerate()
            .filter(|(j, sp)| sp.channel == small.channel && counts[*j] > SMALL_SPEAKER_LINES)
            .map(|(_, sp)| sp)
            .collect();
        let by_voice = small.voice.as_ref().and_then(|v| {
            main.iter()
                .filter_map(|m| m.voice.as_ref().map(|w| (m, v.iter().zip(w).map(|(a, b)| a * b).sum::<f32>())))
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(m, _)| m.key.clone())
        });
        let by_time = || {
            let mine: Vec<&NewSegment> = segments.iter().filter(|s| s.speaker.as_deref() == Some(small.key.as_str())).collect();
            segments
                .iter()
                .filter(|s| s.channel == small.channel)
                .filter_map(|s| {
                    let key = s.speaker.as_deref()?;
                    main.iter().any(|m| m.key == key).then_some(s)
                })
                .min_by_key(|s| mine.iter().map(|m| (m.start_ms - s.start_ms).abs()).min().unwrap_or(i64::MAX))
                .and_then(|s| s.speaker.clone())
        };
        if let Some(into) = by_voice.or_else(by_time) {
            moves.push((small.key.clone(), into));
        }
    }
    for s in segments.iter_mut() {
        if let Some((_, into)) = moves.iter().find(|(from, _)| s.speaker.as_deref() == Some(from.as_str())) {
            s.speaker = Some(into.clone());
        }
    }
    speakers.retain(|sp| !moves.iter().any(|(from, _)| *from == sp.key));
    moves.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start_ms: i64, channel: &str, speaker: &str) -> NewSegment {
        NewSegment {
            channel: channel.into(),
            start_ms,
            end_ms: start_ms + 1000,
            language: None,
            text: "x".into(),
            confidence: None,
            speaker: Some(speaker.into()),
            overlap: false,
        }
    }

    fn voice(key: &str, channel: &str, v: Option<[f32; 2]>) -> NewSpeaker {
        NewSpeaker { key: key.into(), channel: channel.into(), voice: v.map(|v| v.to_vec()) }
    }

    #[test]
    fn small_speakers_join_the_closest_main_voice_on_their_channel() {
        let mut speakers = vec![
            voice("system-0", "system", Some([1.0, 0.0])),
            voice("system-1", "system", Some([0.0, 1.0])),
            voice("system-2", "system", Some([0.2, 0.98])), // a fragment that sounds like system-1
            voice("system-3", "system", None),               // a fragment with no voiceprint
            voice("microphone-0", "microphone", Some([0.0, 1.0])),
        ];
        let mut segments: Vec<NewSegment> = (0..4).map(|i| line(i * 1000, "system", "system-0")).collect();
        segments.extend((0..4).map(|i| line(10_000 + i * 1000, "system", "system-1")));
        segments.push(line(2_500, "system", "system-2"));
        segments.push(line(13_500, "system", "system-3"));
        segments.push(line(20_000, "microphone", "microphone-0"));
        segments.sort_by_key(|s| s.start_ms);

        assert_eq!(fold_small_speakers(&mut speakers, &mut segments), 2);
        let who = |t: i64| segments.iter().find(|s| s.start_ms == t).unwrap().speaker.clone().unwrap();
        assert_eq!(who(2_500), "system-1", "by voice, even though system-0 spoke closer in time");
        assert_eq!(who(13_500), "system-1", "no voiceprint: the nearest line's speaker");
        assert_eq!(who(20_000), "microphone-0", "a channel's only speaker is never folded away");
        assert_eq!(speakers.iter().map(|s| s.key.as_str()).collect::<Vec<_>>(), ["system-0", "system-1", "microphone-0"]);
    }

    fn s(start_ms: i64, end_ms: i64) -> wisp_transcription::Segment {
        wisp_transcription::Segment { start_ms, end_ms, text: "x".into(), confidence: 0.9 }
    }

    #[test]
    fn live_commits_all_but_the_tail() {
        let (keep, next) = live_commit(&[s(0, 4000), s(4000, 9000), s(9000, 14500)], 0, 15000);
        assert_eq!(keep.len(), 2);
        assert_eq!(next, 9000);
    }

    #[test]
    fn live_skips_silence_but_keeps_its_tail() {
        assert_eq!(live_commit(&[], 10000, 25000), (vec![], 23000));
    }

    #[test]
    fn live_waits_for_a_break_unless_the_window_is_long() {
        assert_eq!(live_commit(&[s(0, 14800)], 0, 15000).1, 0);
        let (keep, next) = live_commit(&[s(0, 31000)], 0, 31000);
        assert_eq!((keep.len(), next), (1, 31000));
    }
}
