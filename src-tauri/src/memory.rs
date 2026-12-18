//! Persistent memory (FR-17). After a summary, a `memory` job asks Wisp AI
//! for lasting facts (people, projects, topics, terms) in the meeting; they
//! wait as suggestions until the user approves each one on the Memory page.
//! Same model and waits as summaries; quiet (no notification). The user can
//! turn suggestions off, and edit, disable or delete any entry.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use wisp_llm::client::EngineProcess;
use wisp_storage::{ActionItem, Job, MemoryEntry, MemorySuggestion};

use crate::error::{AppError, AppResult};
use crate::intelligence::{active_model, engine_path, plan, NO_ENGINE, NO_MODEL};
use crate::state::AppState;

pub const JOB_KIND: &str = "memory";
pub const EVENT_CHANGED: &str = "memory://changed";
/// Whether Wisp AI suggests memories after each summary (default on).
pub const SETTING_SUGGEST: &str = "memory.suggest";

pub fn suggest_enabled(state: &AppState) -> bool {
    state.db().ok().and_then(|db| db.get_setting(SETTING_SUGGEST).ok().flatten()).and_then(|v| v.as_bool()).unwrap_or(true)
}

pub fn changed(app: &AppHandle) {
    let _ = app.emit(EVENT_CHANGED, ());
}

/// Queues memory suggestions for a meeting (after a summary, or on request).
pub fn enqueue(app: &AppHandle, meeting_id: &str, run_now: bool) -> AppResult<Job> {
    let state = app.state::<AppState>();
    if state.active()?.as_ref().is_some_and(|a| a.meeting_id == meeting_id) {
        return Err(AppError::msg("Stop the recording first"));
    }
    if let Some(p) = crate::cloud::provider_for(&state, crate::cloud::Task::Memory, None) {
        crate::cloud::check_approved(&state, crate::cloud::Task::Memory, &p, &[meeting_id.to_string()])?;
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
    let options = serde_json::json!({ "runNow": run_now }).to_string();
    let job = state.db()?.enqueue_job_with(meeting_id, JOB_KIND, false, Some(&options))?;
    crate::transcription::wake(app);
    Ok(job)
}

/// After a summary: suggest memories when the user has that on.
pub fn after_summary(app: &AppHandle, meeting_id: &str) {
    if !suggest_enabled(&app.state::<AppState>()) {
        return;
    }
    if let Err(e) = enqueue(app, meeting_id, false) {
        tracing::info!(error = %e, "memories not suggested");
    }
}

pub fn run_job(app: &AppHandle, job: &Job, cancel: Arc<AtomicBool>, set_killer: &dyn Fn(Arc<dyn Fn() + Send + Sync>)) -> AppResult<usize> {
    let state = app.state::<AppState>();
    let (input, _) = crate::intelligence::input(&state, &job.meeting_id)?;
    if input.lines.is_empty() {
        return Ok(0);
    }
    let started = std::time::Instant::now();
    let (mut proc, model_name, ctx) = match crate::cloud::provider_for(&state, crate::cloud::Task::Memory, None) {
        Some(p) => {
            let backend = crate::cloud::backend(&state, crate::cloud::Task::Memory, &p, std::slice::from_ref(&job.meeting_id))?;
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
    let facts = wisp_llm::memory::extract(&mut proc, &input, ctx, &cancelled);
    if let crate::cloud::Engine::Cloud(c) = &proc {
        crate::cloud::log_sent(&state, crate::cloud::Task::Memory, Some(&job.meeting_id), c, "facts wait as suggestions");
    }
    let local = matches!(proc, crate::cloud::Engine::Local(_));
    drop(proc);
    if cancelled() {
        return Err(AppError::msg("cancelled"));
    }
    let facts = facts.map_err(AppError::msg)?;
    let items: Vec<MemorySuggestion> = facts
        .into_iter()
        .map(|f| MemorySuggestion { kind: f.kind, subject: f.subject, detail: f.detail, segment_ids: f.segment_ids })
        .collect();
    let added = state.db()?.save_memory_suggestions(&job.meeting_id, &items)?;
    if !local {
        changed(app);
        return Ok(added);
    }
    state.db()?.log_privacy_event(
        "memory_suggested_locally",
        Some(&job.meeting_id),
        Some(&format!(
            "{} fact(s) found, {added} new suggestion(s) with {} on this computer ({:.0}s); nothing left this device",
            items.len(),
            model_name,
            started.elapsed().as_secs_f64()
        )),
    )?;
    changed(app);
    Ok(added)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DecisionRef {
    pub id: String,
    pub meeting_id: String,
    pub meeting_title: String,
    pub started_at: String,
    pub description: String,
    pub status: String,
}

/// Everything the Memory page shows.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryOverview {
    pub entries: Vec<MemoryEntry>,
    /// Decisions across meetings, newest first (FR-17.03).
    pub decisions: Vec<DecisionRef>,
    /// Open, confirmed action items: commitments (FR-17.03).
    pub commitments: Vec<ActionItem>,
    pub suggest: bool,
}

pub fn overview(app: &AppHandle) -> AppResult<MemoryOverview> {
    let state = app.state::<AppState>();
    let db = state.db()?;
    let decisions = db
        .recent_decisions(None, 30)?
        .into_iter()
        .map(|(d, title, started_at)| DecisionRef {
            id: d.id,
            meeting_id: d.meeting_id,
            meeting_title: title,
            started_at,
            description: d.description,
            status: d.status,
        })
        .collect();
    let commitments = db
        .list_actions(None)?
        .into_iter()
        .filter(|a| !matches!(a.status.as_str(), "completed" | "cancelled"))
        .take(30)
        .collect();
    let entries = db.list_memory()?;
    drop(db);
    Ok(MemoryOverview { entries, decisions, commitments, suggest: suggest_enabled(&state) })
}
