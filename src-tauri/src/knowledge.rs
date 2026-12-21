//! Search by meaning (FR-15.02/03) and the retrieval behind Ask AI.
//!
//! Each meeting's passages (see `wisp_storage::Db::passages`) get a vector
//! from the local search model (Wisp Search, a GGUF embedding model run by the
//! `wisp-llm` engine). Indexing runs as `index` jobs on the shared queue,
//! which reuse the vector of every passage whose text has not changed.
//! Queries use a separate, short-lived engine that closes when idle. Nothing
//! leaves the computer; without the model, search uses keywords only.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use wisp_llm::client::EngineProcess;
use wisp_llm::protocol::EngineSettings;
use wisp_models::ModelSpec;
use wisp_storage::{Job, PassageHit, SearchHit, SearchQuery, SEARCH_DIMS};

use crate::error::{AppError, AppResult};
use crate::intelligence::{engine_path, NO_ENGINE};
use crate::state::AppState;

pub const JOB_KIND: &str = "index";
pub const MODEL_KIND: &str = "text-embedding";
pub const EVENT_INDEXED: &str = "search://indexed";
/// Longest passage the model reads, in tokens.
const PASSAGE_TOKENS: u32 = 512;
/// The query engine closes after this long without a search.
const IDLE: Duration = Duration::from_secs(180);

/// Qwen3-Embedding queries carry a one-line task; passages are embedded as
/// they are.
const QUERY_TASK: &str =
    "Given a question or search words, find passages of meeting transcripts, summaries, decisions, action items and notes that answer or mention it";

pub fn query_text(q: &str) -> String {
    format!("Instruct: {QUERY_TASK}\nQuery: {}", q.trim())
}

/// The installed search model and its file, if any.
pub fn search_model(state: &AppState) -> Option<(ModelSpec, PathBuf)> {
    let store = crate::models::store(state);
    let m = wisp_models::installed_of_kind(&store, MODEL_KIND)?;
    let path = store.path(&m);
    Some((m, path))
}

fn engine_settings() -> EngineSettings {
    EngineSettings { ctx_size: 2048, threads: 0, gpu: cfg!(target_os = "macos") }
}

// ---- indexing ------------------------------------------------------------------

/// Queues a meeting to be indexed (deduplicated) when the search model is
/// installed. Cheap to call after any change to a meeting.
pub fn touch(app: &AppHandle, meeting_id: &str) {
    let state = app.state::<AppState>();
    if search_model(&state).is_none() {
        return;
    }
    let queued = state.db().and_then(|db| Ok(db.enqueue_job(meeting_id, JOB_KIND, false)?));
    match queued {
        Ok(_) => crate::transcription::wake(app),
        Err(e) => tracing::warn!(error = %e, "could not queue search indexing"),
    }
}

/// Queues every meeting that is not indexed with the current model (after
/// the model is installed, and at start).
pub fn index_all(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Some((model, _)) = search_model(&state) else { return };
    let ids = state.db().and_then(|db| Ok(db.meetings_to_index(&model.id)?)).unwrap_or_default();
    for id in &ids {
        if let Ok(db) = state.db() {
            let _ = db.enqueue_job(id, JOB_KIND, false);
        }
    }
    if !ids.is_empty() {
        tracing::info!(count = ids.len(), "queued meetings for search by meaning");
        crate::transcription::wake(app);
    }
}

/// Index jobs wait only for a recording to end: they are small, so they run
/// on battery too.
pub fn may_start(deferral: Option<&str>) -> bool {
    deferral != Some("recording")
}

/// Embeds the passages that changed and saves the meeting's index. Returns
/// how many passages were embedded.
pub fn run_job(app: &AppHandle, job: &Job, set_killer: &dyn Fn(Arc<dyn Fn() + Send + Sync>)) -> AppResult<usize> {
    let state = app.state::<AppState>();
    let Some((model, path)) = search_model(&state) else {
        return Ok(0); // removed since it was queued
    };
    let (passages, stored) = {
        let db = state.db()?;
        let passages = db.passages(&job.meeting_id)?;
        let signature = wisp_storage::Db::passages_signature(&passages);
        if db.index_state(&job.meeting_id)? == Some((model.id.clone(), signature)) {
            return Ok(0);
        }
        let stored = if db.index_state(&job.meeting_id)?.is_some_and(|(m, _)| m == model.id) {
            db.stored_vectors(&job.meeting_id)?
        } else {
            Default::default()
        };
        (passages, stored)
    };
    let missing: Vec<String> = {
        let mut seen = std::collections::HashSet::new();
        passages.iter().filter(|p| !stored.contains_key(&p.text) && seen.insert(p.text.clone())).map(|p| p.text.clone()).collect()
    };
    let mut fresh = std::collections::HashMap::new();
    if !missing.is_empty() {
        let engine = engine_path().ok_or_else(|| AppError::msg(NO_ENGINE))?;
        let mut proc = EngineProcess::spawn(&engine, path.clone(), engine_settings()).map_err(AppError::msg)?;
        let killer = proc.killer();
        set_killer(Arc::new(move || killer.kill()));
        for batch in missing.chunks(16) {
            let vectors = proc.embed(&path, batch, SEARCH_DIMS as u32, PASSAGE_TOKENS).map_err(AppError::msg)?;
            fresh.extend(batch.iter().cloned().zip(vectors));
        }
    }
    let items: Vec<_> = passages
        .into_iter()
        .filter_map(|p| {
            let v = stored.get(&p.text).or_else(|| fresh.get(&p.text))?.clone();
            Some((p, v))
        })
        .collect();
    {
        let db = state.db()?;
        // Saved against the passages read above; a change made meanwhile
        // queued another job, which will catch it.
        let signature = wisp_storage::Db::passages_signature(&items.iter().map(|(p, _)| p.clone()).collect::<Vec<_>>());
        db.save_index(&job.meeting_id, &model.id, &signature, &items)?;
    }
    let _ = app.emit(EVENT_INDEXED, &job.meeting_id);
    Ok(missing.len())
}

/// Forgets every vector (the search model was deleted).
pub fn clear(app: &AppHandle) {
    if let Ok(db) = app.state::<AppState>().db() {
        if let Err(e) = db.clear_semantic_index() {
            tracing::warn!(error = %e, "could not clear the search index");
        }
    }
    if let Some(q) = app.try_state::<QueryEngine>() {
        if let Ok(mut e) = q.0.lock() {
            *e = None;
        }
    }
}

// ---- queries --------------------------------------------------------------------

/// The engine behind search and Ask AI: keeps the search model (and, once a
/// question is asked, the Wisp AI model) loaded between uses, and closes
/// after a few idle minutes.
#[derive(Default)]
pub struct QueryEngine(Mutex<Option<Slot>>);

struct Slot {
    proc: EngineProcess,
    /// The chat model it was started for (None: search only).
    chat: Option<PathBuf>,
    settings: EngineSettings,
    used: Instant,
}

/// Runs `f` with the interactive engine, started for `chat` (or search only).
pub(crate) fn with_engine<T>(app: &AppHandle, chat: Option<(PathBuf, EngineSettings)>, f: impl FnOnce(&mut EngineProcess) -> Result<T, String>) -> AppResult<T> {
    let engine = engine_path().ok_or_else(|| AppError::msg(NO_ENGINE))?;
    let q = app.state::<QueryEngine>();
    let mut slot = q.0.lock().map_err(|_| AppError::msg("AI engine lock poisoned"))?;
    let reuse = match (&*slot, &chat) {
        (Some(s), Some((p, set))) => s.chat.as_ref() == Some(p) && s.settings == *set,
        (Some(_), None) => true,
        (None, _) => false,
    };
    if !reuse {
        let (model, settings) = match &chat {
            Some((p, s)) => (p.clone(), *s),
            None => (PathBuf::new(), engine_settings()),
        };
        let proc = EngineProcess::spawn(&engine, model, settings).map_err(AppError::msg)?;
        let fresh = slot.is_none();
        *slot = Some(Slot { proc, chat: chat.as_ref().map(|c| c.0.clone()), settings, used: Instant::now() });
        if fresh {
            spawn_reaper(app.clone());
        }
    }
    let s = slot.as_mut().expect("just set");
    s.used = Instant::now();
    let out = f(&mut s.proc);
    if out.as_ref().err().is_some_and(|e| e == wisp_llm::client::CRASHED) {
        *slot = None; // starts again next time
    }
    out.map_err(AppError::msg)
}

/// The vector of a query, or None without a search model.
pub fn embed_query(app: &AppHandle, text: &str) -> AppResult<Option<Vec<f32>>> {
    let state = app.state::<AppState>();
    let Some((_, path)) = search_model(&state) else { return Ok(None) };
    let v = with_engine(app, None, |p| p.embed(&path, &[query_text(text)], SEARCH_DIMS as u32, 128))?;
    Ok(v.into_iter().next())
}

fn spawn_reaper(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(30));
        let q = app.state::<QueryEngine>();
        let Ok(mut slot) = q.0.lock() else { return };
        match slot.as_ref() {
            None => return,
            Some(s) if s.used.elapsed() > IDLE => {
                *slot = None;
                return;
            }
            Some(_) => {}
        }
    });
}


#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    pub hits: Vec<SearchHit>,
    /// Whether meaning was searched too (the search model is installed).
    pub semantic: bool,
    /// Meetings not indexed for meaning yet.
    pub pending: usize,
}

/// Keyword search, joined with search by meaning when the model is there.
pub fn search(app: &AppHandle, q: &SearchQuery) -> AppResult<SearchResults> {
    let state = app.state::<AppState>();
    let limit = q.limit.unwrap_or(100).clamp(1, 500);
    let keyword = state.db()?.search(q)?;
    let Some((model, _)) = search_model(&state) else {
        return Ok(SearchResults { hits: keyword, semantic: false, pending: 0 });
    };
    let semantic = match embed_query(app, &q.text) {
        Ok(Some(v)) => state.db()?.semantic_search(&v, q, 40)?,
        Ok(None) => Vec::new(),
        Err(e) => {
            tracing::warn!(error = %e, "search by meaning failed; keywords only");
            Vec::new()
        }
    };
    let pending = state.db()?.meetings_to_index(&model.id)?.len();
    tracing::debug!(
        keyword = keyword.len(),
        near = semantic.len(),
        nearest = semantic.first().map(|h| h.distance),
        "search"
    );
    Ok(SearchResults { hits: wisp_storage::merge_hits(keyword, &semantic, &q.text, limit), semantic: true, pending })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchStatus {
    /// The search model's id when installed.
    pub model: Option<String>,
    pub indexed_meetings: i64,
    pub passages: i64,
    pub pending: usize,
}

pub fn status(app: &AppHandle) -> AppResult<SearchStatus> {
    let state = app.state::<AppState>();
    let Some((model, _)) = search_model(&state) else {
        return Ok(SearchStatus { model: None, indexed_meetings: 0, passages: 0, pending: 0 });
    };
    let db = state.db()?;
    let (indexed_meetings, passages) = db.index_stats(&model.id)?;
    let pending = db.meetings_to_index(&model.id)?.len();
    Ok(SearchStatus { model: Some(model.id), indexed_meetings, passages, pending })
}

// ---- Ask AI (FR-16) -------------------------------------------------------------

pub const NO_SEARCH_MODEL: &str = "Ask AI needs Wisp Search to find the parts of your meetings that answer a question. Download it in Settings → AI Models.";
/// Passages farther than this are not given to Wisp AI.
const MAX_ASK_DISTANCE: f32 = 0.72;
/// Passages given to Wisp AI at most.
const ASK_SOURCES: usize = 12;

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AskRequest {
    pub question: String,
    /// Ask about one meeting only.
    pub meeting_id: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub include_archived: bool,
    /// Where to answer: "local", a provider id, or None for the default route.
    #[serde(default)]
    pub engine: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AskSource {
    /// The number the answer cites, e.g. 2 for "[2]".
    pub n: usize,
    pub meeting_id: String,
    pub meeting_title: String,
    pub started_at: String,
    pub kind: String,
    pub ref_id: String,
    pub start_ms: Option<i64>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AskResult {
    /// False when the meetings searched do not answer the question.
    pub found: bool,
    pub answer: String,
    /// The cited passages (found), or the closest ones (not found).
    pub sources: Vec<AskSource>,
    /// How many passages Wisp AI read.
    pub considered: usize,
    pub millis: u64,
}

fn clock(ms: i64) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

fn label(h: &PassageHit) -> String {
    let date = chrono::DateTime::parse_from_rfc3339(&h.started_at)
        .map(|d| d.with_timezone(&chrono::Local).format("%-d %b %Y").to_string())
        .unwrap_or_default();
    let what = match h.passage.kind.as_str() {
        "line" => format!("transcript {}–{}", clock(h.passage.start_ms.unwrap_or(0)), clock(h.passage.end_ms.unwrap_or(0))),
        "summary" => "summary".into(),
        "decision" => "decision".into(),
        "action" => "action item".into(),
        "notes" => "the user's notes".into(),
        k => k.into(),
    };
    format!("{} · {date} · {what}", h.meeting_title)
}

/// The passages a question is answered from: nearest in meaning, plus any
/// exact keyword matches (names, numbers), plus the closest decisions and
/// actions; best first.
fn sources_for(app: &AppHandle, req: &AskRequest, query: &SearchQuery) -> AppResult<Vec<PassageHit>> {
    let state = app.state::<AppState>();
    let v = embed_query(app, &req.question)?.ok_or_else(|| AppError::msg(NO_SEARCH_MODEL))?;
    let db = state.db()?;
    let near = db.semantic_search(&v, query, 40)?;
    let mut out: Vec<PassageHit> = Vec::new();
    let push = |h: PassageHit, out: &mut Vec<PassageHit>| {
        if !out.iter().any(|o| o.id == h.id) {
            out.push(h);
        }
    };
    for h in near.iter().filter(|h| h.distance <= MAX_ASK_DISTANCE).take(ASK_SOURCES - 4).cloned() {
        push(h, &mut out);
    }
    // Exact words (a name, a ticket number) the meaning search may miss.
    let kw = db.search(&SearchQuery { limit: Some(6), ..query.clone() }).unwrap_or_default();
    for h in kw {
        if let Some(p) = db.passage_for(&h)? {
            push(p, &mut out);
        }
    }
    for h in near.iter().filter(|h| (h.passage.kind == "decision" || h.passage.kind == "action") && h.distance <= MAX_ASK_DISTANCE).take(3).cloned() {
        push(h, &mut out);
    }
    out.truncate(ASK_SOURCES);
    // Keep each meeting's passages in time order next to each other; the
    // model reads a story more reliably than a shuffled list.
    let rank: std::collections::HashMap<String, usize> =
        out.iter().enumerate().rev().map(|(i, h)| (h.meeting_id.clone(), i)).collect();
    out.sort_by_key(|h| (rank[&h.meeting_id], h.passage.start_ms.unwrap_or(i64::MAX)));
    Ok(out)
}

/// Answers a question about one meeting or all of them, from retrieved
/// passages only, with citations.
pub fn ask(app: &AppHandle, req: &AskRequest) -> AppResult<AskResult> {
    let started = Instant::now();
    let question = req.question.trim();
    if question.is_empty() {
        return Err(AppError::msg("Type a question"));
    }
    if question.chars().count() > 1000 {
        return Err(AppError::msg("That question is too long; keep it under 1,000 characters"));
    }
    let state = app.state::<AppState>();
    let cloud = crate::cloud::provider_for(&state, crate::cloud::Task::Ask, req.engine.as_deref());
    let local = match cloud {
        Some(_) => None,
        None => {
            let model = crate::intelligence::active_model(&state)?.ok_or_else(|| AppError::msg(crate::intelligence::NO_MODEL))?;
            let plan = crate::intelligence::plan(&state, &model)?;
            Some((crate::models::store(&state).path(&model), plan.settings))
        }
    };
    let query = SearchQuery {
        text: question.to_string(),
        meeting_id: req.meeting_id.clone(),
        from: req.from.clone(),
        to: req.to.clone(),
        include_archived: req.include_archived || req.meeting_id.is_some(),
        limit: None,
    };
    let hits = sources_for(app, req, &query)?;
    let sources: Vec<wisp_llm::ask::Source> = hits.iter().map(|h| wisp_llm::ask::Source { label: label(h), text: h.passage.text.clone() }).collect();
    let today = chrono::Local::now().format("%A %-d %B %Y").to_string();
    let (answer, used) = match (&cloud, local) {
        (Some(p), _) => {
            // Only the excerpts' meetings are involved; each must be approved.
            let mut ids: Vec<String> = hits.iter().map(|h| h.meeting_id.clone()).collect();
            ids.sort();
            ids.dedup();
            let mut backend = crate::cloud::backend(&state, crate::cloud::Task::Ask, p, &ids)?;
            let r = wisp_llm::ask::ask(&mut backend, question, &sources, &today, crate::cloud::CLOUD_CTX);
            // One entry per meeting, so each meeting's privacy log shows it.
            for id in &ids {
                let n = hits.iter().filter(|h| &h.meeting_id == id).count();
                crate::cloud::log_sent(&state, crate::cloud::Task::Ask, Some(id), &backend, &format!("{n} excerpt(s) from this meeting, of {} sent", sources.len()));
            }
            r.map_err(AppError::msg)?
        }
        (None, Some((chat, settings))) => {
            let ctx = settings.ctx_size;
            with_engine(app, Some((chat, settings)), |p| wisp_llm::ask::ask(p, question, &sources, &today, ctx))?
        }
        (None, None) => unreachable!(),
    };
    let source = |n: usize| {
        let h = &hits[n - 1];
        AskSource {
            n,
            meeting_id: h.meeting_id.clone(),
            meeting_title: h.meeting_title.clone(),
            started_at: h.started_at.clone(),
            kind: h.passage.kind.clone(),
            ref_id: h.passage.ref_id.clone(),
            start_ms: h.passage.start_ms,
            text: h.passage.text.clone(),
        }
    };
    let shown: Vec<AskSource> = if answer.found {
        answer.sources.iter().map(|n| source(*n)).collect()
    } else {
        // The closest passages, so the user can look for themselves.
        let mut by_distance: Vec<usize> = (1..=used.min(hits.len())).collect();
        by_distance.sort_by(|a, b| hits[a - 1].distance.total_cmp(&hits[b - 1].distance));
        by_distance.into_iter().take(3).map(source).collect()
    };
    if let (Ok(db), None) = (state.db(), &cloud) {
        let scope = if req.meeting_id.is_some() { "one meeting" } else { "all meetings" };
        let _ = db.log_privacy_event(
            "asked_locally",
            req.meeting_id.as_deref(),
            Some(&format!("Asked Wisp AI about {scope}: read {used} passage(s) on this computer; nothing left this device")),
        );
    }
    Ok(AskResult {
        found: answer.found,
        answer: answer.text,
        sources: shown,
        considered: used,
        millis: started.elapsed().as_millis() as u64,
    })
}
