//! Transcript translation (ML-05 / EXP-02) as `translate` jobs on the shared
//! queue, with the same Wisp AI model and the same waits as summaries (not
//! while recording; on battery only if allowed). Translations are saved
//! batch by batch next to the original lines, which stay the record.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use wisp_llm::client::EngineProcess;
use wisp_llm::translate::{self, Line};
use wisp_storage::Job;

use crate::error::{AppError, AppResult};
use crate::intelligence::{active_model, engine_path, plan, NO_ENGINE, NO_MODEL};
use crate::state::AppState;

pub const JOB_KIND: &str = "translate";
pub const EVENT_PROGRESS: &str = "translation://progress";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TranslateOptions {
    /// Target language name, e.g. "Tamil".
    pub language: String,
    /// Run even on battery (same field as summaries, so the queue's waits apply).
    pub run_now: bool,
    /// Where to run: "local", a provider id, or None for the default route.
    pub engine: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub meeting_id: String,
    pub job_id: String,
    /// "loading" or "translating".
    pub stage: String,
    pub percent: i32,
    pub language: String,
}

pub fn enqueue(app: &AppHandle, meeting_id: &str, language: &str, run_now: bool, engine: Option<String>) -> AppResult<Job> {
    let language = language.trim();
    if language.is_empty() || language.chars().count() > 40 || language.eq_ignore_ascii_case("auto") {
        return Err(AppError::msg("Choose a language to translate into"));
    }
    let state = app.state::<AppState>();
    if state.active()?.as_ref().is_some_and(|a| a.meeting_id == meeting_id) {
        return Err(AppError::msg("Stop the recording before translating it"));
    }
    if let Some(p) = crate::cloud::provider_for(&state, crate::cloud::Task::Translate, engine.as_deref()) {
        crate::cloud::check_approved(&state, crate::cloud::Task::Translate, &p, &[meeting_id.to_string()])?;
    } else {
        if active_model(&state)?.is_none() {
            return Err(AppError::msg(NO_MODEL));
        }
        if engine_path().is_none() {
            return Err(AppError::msg(NO_ENGINE));
        }
    }
    if state.db()?.transcript(meeting_id)?.is_empty() {
        return Err(AppError::msg("This meeting has no transcript yet. Transcribe it first."));
    }
    let json = serde_json::to_string(&TranslateOptions { language: language.to_string(), run_now, engine }).map_err(|e| AppError::msg(e.to_string()))?;
    let job = state.db()?.enqueue_job_with(meeting_id, JOB_KIND, false, Some(&json))?;
    crate::transcription::wake(app);
    Ok(job)
}

/// A new summary of a translated meeting is translated too, into the same
/// language (it waits in the queue like any translation).
pub fn after_summary(app: &AppHandle, meeting_id: &str) {
    let lang = app.state::<AppState>().db().ok().and_then(|db| db.translation_language(meeting_id).ok().flatten());
    if let Some(lang) = lang {
        if let Err(e) = enqueue(app, meeting_id, &lang, false, None) {
            tracing::info!(error = %e, "summary not translated");
        }
    }
}

pub fn run_job(app: &AppHandle, job: &Job, cancel: Arc<AtomicBool>, set_killer: &dyn Fn(Arc<dyn Fn() + Send + Sync>)) -> AppResult<usize> {
    let state = app.state::<AppState>();
    let options: TranslateOptions = serde_json::from_str(&job.options).unwrap_or_default();
    if options.language.trim().is_empty() {
        return Err(AppError::msg("No language was chosen for this translation"));
    }
    let cloud = crate::cloud::provider_for(&state, crate::cloud::Task::Translate, options.engine.as_deref());
    let lang = options.language.clone();

    // What still needs translating. Same language: only what has no
    // translation yet (new lines, a new summary, edited actions). A new
    // language replaces everything.
    let (lines, intel): (Vec<Line>, Vec<(String, String)>) = {
        let db = state.db()?;
        let transcript = db.transcript(&job.meeting_id)?;
        if transcript.is_empty() {
            return Err(AppError::msg("This meeting has no transcript yet. Transcribe it first."));
        }
        let same = db.translation_language(&job.meeting_id)?.as_deref() == Some(lang.as_str());
        let done = if same { db.intel_translations(&job.meeting_id)? } else { Default::default() };
        let lines = transcript
            .into_iter()
            .filter(|s| !same || s.translated_text.is_none())
            .map(|s| Line { id: s.id, text: s.text })
            .collect();
        let intel = db.intel_sources(&job.meeting_id)?.into_iter().filter(|(k, _)| !done.contains_key(k)).collect();
        (lines, intel)
    };
    let total = lines.len() + intel.len();
    if total == 0 {
        return Ok(0);
    }
    let emit = |stage: &str, percent: i32| {
        let _ = app.emit(
            EVENT_PROGRESS,
            ProgressEvent {
                meeting_id: job.meeting_id.clone(),
                job_id: job.id.clone(),
                stage: stage.into(),
                percent: percent.clamp(0, 100),
                language: lang.clone(),
            },
        );
    };
    emit("loading", 0);
    let started = std::time::Instant::now();
    let (mut proc, model_name, ctx) = match &cloud {
        Some(p) => {
            let backend = crate::cloud::backend(&state, crate::cloud::Task::Translate, p, std::slice::from_ref(&job.meeting_id))?;
            (crate::cloud::Engine::Cloud(Box::new(backend)), String::new(), crate::cloud::CLOUD_CTX)
        }
        None => {
            let model = active_model(&state)?.ok_or_else(|| AppError::msg(NO_MODEL))?;
            let engine = engine_path().ok_or_else(|| AppError::msg(NO_ENGINE))?;
            let plan = plan(&state, &model)?;
            let proc = EngineProcess::spawn(&engine, crate::models::store(&state).path(&model), plan.settings).map_err(AppError::msg)?;
            let killer = proc.killer();
            set_killer(Arc::new(move || killer.kill()));
            (crate::cloud::Engine::Local(proc), model.name.clone(), plan.settings.ctx_size)
        }
    };
    let cancelled = || cancel.load(Ordering::Relaxed);
    if cancelled() {
        return Err(AppError::msg("cancelled"));
    }
    let mut save_err: Option<AppError> = None;

    // Run in a block so a cloud send is logged even when it stops early.
    let outcome = (|| -> AppResult<(usize, usize)> {
    // 1. Transcript lines (this also sets the meeting's translation language).
    let mut n_lines = 0;
    if !lines.is_empty() {
        let r = translate::translate(
            &mut proc,
            &lines,
            &lang,
            ctx,
            translate::Progress {
                on_lines: &mut |done, _| emit("translating", (done * 100 / total) as i32),
                cancelled: &cancelled,
            },
            &mut |batch| {
                // Saved as it goes: a long meeting keeps what is done if stopped.
                if let Err(e) = state.db().and_then(|db| Ok(db.save_translations(&job.meeting_id, &lang, batch)?)) {
                    save_err.get_or_insert(e);
                }
                let _ = app.emit(crate::recording::EVENT_MEETINGS_CHANGED, ());
            },
        );
        if cancelled() {
            return Err(AppError::msg("cancelled"));
        }
        n_lines = r.map_err(|e| AppError::msg(e.to_string()))?;
        if n_lines == 0 {
            return Err(AppError::msg("The AI model didn't return a usable translation. Try again, or choose a larger model in Settings → AI Models."));
        }
    }

    // 2. Summary, decisions and action items (FR-20.10), checked the same way.
    let mut n_intel = 0;
    let has_language = state.db()?.translation_language(&job.meeting_id)?.as_deref() == Some(lang.as_str());
    if !intel.is_empty() && has_language {
        let sources: std::collections::HashMap<&str, &str> = intel.iter().map(|(k, t)| (k.as_str(), t.as_str())).collect();
        let items: Vec<Line> = intel.iter().map(|(k, t)| Line { id: k.clone(), text: t.clone() }).collect();
        let offset = lines.len();
        let r = translate::translate(
            &mut proc,
            &items,
            &lang,
            ctx,
            translate::Progress {
                on_lines: &mut |done, _| emit("translating", ((offset + done) * 100 / total) as i32),
                cancelled: &cancelled,
            },
            &mut |batch| {
                let rows: Vec<(String, String, String)> = batch
                    .iter()
                    .filter_map(|(k, t)| sources.get(k.as_str()).map(|src| (k.clone(), src.to_string(), t.clone())))
                    .collect();
                if let Err(e) = state.db().and_then(|db| Ok(db.save_intel_translations(&job.meeting_id, &lang, &rows)?)) {
                    save_err.get_or_insert(e);
                }
                let _ = app.emit(crate::recording::EVENT_MEETINGS_CHANGED, ());
            },
        );
        if cancelled() {
            return Err(AppError::msg("cancelled"));
        }
        // A summary item that fails stays in the original; the transcript
        // translation is still worth keeping.
        n_intel = r.unwrap_or(0);
    }
    Ok((n_lines, n_intel))
    })();
    if let crate::cloud::Engine::Cloud(c) = &proc {
        let what = match &outcome {
            Ok((l, i)) => format!("{l} line(s) and {i} summary item(s) into {lang}"),
            Err(_) => format!("into {lang}; stopped before finishing"),
        };
        crate::cloud::log_sent(&state, crate::cloud::Task::Translate, Some(&job.meeting_id), c, &what);
    }
    let (n_lines, n_intel) = outcome?;
    let local = matches!(proc, crate::cloud::Engine::Local(_));
    drop(proc);
    if let Some(e) = save_err {
        return Err(e);
    }
    if n_lines + n_intel == 0 {
        return Err(AppError::msg("The AI model didn't return a usable translation. Try again, or choose a larger model in Settings → AI Models."));
    }
    if !local {
        return Ok(n_lines + n_intel);
    }
    state.db()?.log_privacy_event(
        "translated_locally",
        Some(&job.meeting_id),
        Some(&format!(
            "{n_lines} of {} line(s) and {n_intel} of {} summary item(s) into {lang} with {} on this computer ({:.0}s); nothing left this device",
            lines.len(),
            intel.len(),
            model_name,
            started.elapsed().as_secs_f64()
        )),
    )?;
    Ok(n_lines + n_intel)
}
