//! Meeting intelligence (FR-07, FR-08, FR-10, FR-11, FR-12).
//!
//! Summaries run as `summarize` jobs on the same background queue as
//! transcription (one heavy model at a time), in the `wisp-llm` engine
//! process. They wait while a recording is in progress (capture first,
//! FR-08.07) and, if the user wants, while on battery (FR-08.06). Results
//! are validated by the harness (`wisp-llm`), saved atomically, and AI
//! action items go straight to the to-do list, where the user edits or
//! removes them.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use wisp_llm::client::{EngineProcess, ENGINE_FILE};
use wisp_llm::harness::{self, MeetingInput, Options, Stage, TranscriptLine};
use wisp_llm::protocol::EngineSettings;
use wisp_models::{ModelSpec, ModelState};
use wisp_storage::{AiAction, AiDecision, Job};

use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub const JOB_KIND: &str = "summarize";
pub const EVENT_PROGRESS: &str = "intelligence://progress";

pub const SETTING_MODEL: &str = "ai.modelId";
pub const SETTING_AUTO: &str = "ai.auto";
pub const SETTING_PROFILE: &str = "ai.profile";
pub const SETTING_THREADS: &str = "ai.threads";
pub const SETTING_GPU: &str = "ai.gpu";
pub const SETTING_WAIT_FOR_POWER: &str = "ai.waitForPower";
pub const SETTING_LANGUAGE: &str = "ai.language";
pub const SETTING_TEMPLATE: &str = "ai.template";

pub const NO_MODEL: &str = "No AI model is installed yet. Download one in Settings → AI Models.";
pub const NO_ENGINE: &str = "The AI engine is missing from this copy of Wisp. Reinstall Wisp to restore it.";

/// Automatic titles look like "Meeting — Thu 18 Dec, 10:00" (recording.rs);
/// only those are replaced by a generated title.
const AUTO_TITLE_PREFIX: &str = "Meeting — ";

/// Per-job choices, stored as the job's options.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SummaryOptions {
    pub template: Option<String>,
    pub custom_focus: Option<String>,
    pub language: Option<String>,
    /// Run even on battery.
    pub run_now: bool,
    /// Where to run: "local", a provider id, or None for the default route.
    pub engine: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub meeting_id: String,
    pub job_id: String,
    /// "preparing", "part", "combining", "checking", "loading".
    pub stage: String,
    pub percent: i32,
    pub part: Option<usize>,
    pub parts: Option<usize>,
}

/// Efficient / balanced / maximum (FR-08.03).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Profile {
    Efficient,
    Balanced,
    Maximum,
}

impl Profile {
    fn from_setting(v: Option<&str>) -> Self {
        match v {
            Some("efficient") => Self::Efficient,
            Some("maximum") => Self::Maximum,
            _ => Self::Balanced,
        }
    }
    /// (context tokens, answer tokens, thread share).
    fn plan(self) -> (u32, u32, f32) {
        match self {
            Self::Efficient => (8192, 1500, 0.5),
            Self::Balanced => (16384, 2000, 0.75),
            Self::Maximum => (32768, 3000, 1.0),
        }
    }
}

fn setting(state: &AppState, key: &str) -> Option<serde_json::Value> {
    state.db().ok()?.get_setting(key).ok().flatten()
}

fn bool_setting(state: &AppState, key: &str, default: bool) -> bool {
    setting(state, key).and_then(|v| v.as_bool()).unwrap_or(default)
}

fn str_setting(state: &AppState, key: &str) -> Option<String> {
    setting(state, key).and_then(|v| v.as_str().map(String::from)).filter(|s| !s.is_empty())
}

pub fn auto_enabled(state: &AppState) -> bool {
    bool_setting(state, SETTING_AUTO, true)
}

pub(crate) fn total_ram() -> u64 {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    sys.total_memory()
}

/// Memory other apps aren't using right now (free plus reclaimable).
pub(crate) fn available_ram() -> u64 {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    sys.available_memory()
}

/// The AI model to use: the user's choice if installed, else the most capable
/// installed one that fits this machine.
pub fn active_model(state: &AppState) -> AppResult<Option<ModelSpec>> {
    let store = crate::models::store(state);
    let installed: Vec<ModelSpec> = wisp_models::registry()
        .map_err(|e| AppError::msg(e.to_string()))?
        .into_iter()
        .filter(|m| m.kind == "llm" && store.state(m) == ModelState::Installed)
        .collect();
    if let Some(m) = str_setting(state, SETTING_MODEL).and_then(|id| installed.iter().find(|m| m.id == id).cloned()) {
        return Ok(Some(m));
    }
    let gb = (total_ram() as f64 / 1024f64.powi(3)).round() as u32;
    let mut fitting: Vec<&ModelSpec> = installed.iter().filter(|m| m.min_ram_gb <= gb).collect();
    fitting.sort_by_key(|m| m.min_ram_gb);
    Ok(fitting.last().copied().or(installed.first()).cloned())
}

/// Where the engine lives: next to the Wisp executable (bundled as a sidecar).
pub fn engine_path() -> Option<PathBuf> {
    let p = std::env::current_exe().ok()?.parent()?.join(ENGINE_FILE);
    p.exists().then_some(p)
}

/// KV-cache bytes per context token, from the model size (Qwen3 1.7B–14B
/// with 8 KV heads × 128 dims in f16: ~115–165 KB per token).
fn kv_bytes_per_token(model: &ModelSpec) -> u64 {
    if model.size_bytes > 7_000_000_000 {
        165_000
    } else if model.size_bytes > 2_000_000_000 {
        147_000
    } else {
        115_000
    }
}

/// Context that fits the memory budget (FR-08.04): the model, its working
/// space and a margin must stay within 70 % of this computer's memory, and
/// within what other apps leave free right now, so Wisp AI doesn't push a
/// call app and the browser out to disk. The smallest context (4096) is
/// always allowed when the computer could hold it at all; `None` when it
/// can't even then.
pub fn fit_context(model: &ModelSpec, wanted: u32, total_ram: u64, available_ram: u64) -> Option<u32> {
    let need = |ctx: u32| model.size_bytes + ctx as u64 * kv_bytes_per_token(model) + 600_000_000;
    let budget = total_ram / 10 * 7;
    if need(wanted.min(4096)) > budget {
        return None;
    }
    let room = budget.min(available_ram);
    let mut ctx = wanted;
    while ctx > 4096 && need(ctx) > room {
        ctx /= 2;
    }
    Some(ctx)
}

pub struct Plan {
    pub settings: EngineSettings,
    pub max_output_tokens: u32,
}

pub fn plan(state: &AppState, model: &ModelSpec) -> AppResult<Plan> {
    let profile = Profile::from_setting(str_setting(state, SETTING_PROFILE).as_deref());
    let (wanted_ctx, max_out, share) = profile.plan();
    let ctx = fit_context(model, wanted_ctx, total_ram(), available_ram()).ok_or_else(|| {
        AppError::msg(format!(
            "{} needs more memory than this computer can spare. Choose a smaller AI model in Settings → AI Models.",
            model.name
        ))
    })?;
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4) as f32;
    let auto_threads = ((cores * share).round() as i32).clamp(1, 12);
    let threads = setting(state, SETTING_THREADS).and_then(|v| v.as_i64()).filter(|n| *n > 0).map(|n| n as i32).unwrap_or(auto_threads);
    let gpu = cfg!(target_os = "macos") && bool_setting(state, SETTING_GPU, true);
    Ok(Plan { settings: EngineSettings { ctx_size: ctx, threads, gpu }, max_output_tokens: max_out.min(ctx / 3) })
}

/// Context for live notes: the call app and the live transcript need the
/// computer too, so they get a smaller working space and a few cores.
const LIVE_CTX: u32 = 8192;

/// The plan for AI work that runs while a meeting is being recorded (live
/// notes): at most `LIVE_CTX` of context and a quarter of the cores (2–4).
pub fn plan_while_recording(state: &AppState, model: &ModelSpec) -> AppResult<Plan> {
    let mut p = plan(state, model)?;
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4) as i32;
    p.settings.ctx_size = p.settings.ctx_size.min(LIVE_CTX);
    p.settings.threads = p.settings.threads.min((cores / 4).clamp(2, 4));
    p.max_output_tokens = p.max_output_tokens.min(p.settings.ctx_size / 3);
    Ok(p)
}

/// Whether AI work waits for the power cable (on battery, with that setting on).
pub fn waits_for_power(state: &AppState) -> bool {
    let profile = Profile::from_setting(str_setting(state, SETTING_PROFILE).as_deref());
    bool_setting(state, SETTING_WAIT_FOR_POWER, profile != Profile::Maximum) && crate::power::on_battery() == Some(true)
}

/// The usual kind of meeting (Settings → AI notes).
pub fn default_template(state: &AppState) -> String {
    str_setting(state, SETTING_TEMPLATE).filter(|t| wisp_llm::prompts::is_template(t)).unwrap_or_else(|| "general".into())
}

/// The language notes are written in; `None` for the meeting's own.
pub fn output_language(state: &AppState) -> Option<String> {
    str_setting(state, SETTING_LANGUAGE).filter(|l| l != "auto")
}

/// Why queued summaries are waiting, if they are.
pub fn deferral(app: &AppHandle) -> Option<&'static str> {
    let state = app.state::<AppState>();
    if state.active().ok().is_some_and(|a| a.is_some()) {
        return Some("recording");
    }
    let profile = Profile::from_setting(str_setting(&state, SETTING_PROFILE).as_deref());
    let wait = bool_setting(&state, SETTING_WAIT_FOR_POWER, profile != Profile::Maximum);
    if wait && crate::power::on_battery() == Some(true) {
        return Some("battery");
    }
    None
}

/// Whether a queued summary job may start now.
pub fn may_start(job: &Job, deferral: Option<&str>) -> bool {
    match deferral {
        None => true,
        Some("battery") => serde_json::from_str::<SummaryOptions>(&job.options).map(|o| o.run_now).unwrap_or(false),
        Some(_) => false,
    }
}

/// Queues a summary (deduplicated; a queued one takes the newest options).
pub fn enqueue(app: &AppHandle, meeting_id: &str, mut options: SummaryOptions) -> AppResult<Job> {
    let state = app.state::<AppState>();
    if options.template.as_deref().is_some_and(|t| !wisp_llm::prompts::is_template(t)) {
        return Err(AppError::msg("Unknown meeting template"));
    }
    if options.template.is_none() {
        options.template = str_setting(&state, SETTING_TEMPLATE);
    }
    if let Some(p) = crate::cloud::provider_for(&state, crate::cloud::Task::Summary, options.engine.as_deref()) {
        crate::cloud::check_approved(&state, crate::cloud::Task::Summary, &p, &[meeting_id.to_string()])?;
    } else {
        if active_model(&state)?.is_none() {
            return Err(AppError::msg(NO_MODEL));
        }
        if engine_path().is_none() {
            return Err(AppError::msg(NO_ENGINE));
        }
    }
    let json = serde_json::to_string(&options).map_err(|e| AppError::msg(e.to_string()))?;
    let job = state.db()?.enqueue_job_with(meeting_id, JOB_KIND, false, Some(&json))?;
    crate::transcription::wake(app);
    Ok(job)
}


/// Queues a summary after a transcript, if automatic summaries are on and a
/// model and the engine are available. Never fails the caller.
pub fn after_transcript(app: &AppHandle, meeting_id: &str) {
    let state = app.state::<AppState>();
    if !auto_enabled(&state) {
        return;
    }
    // Never replace a summary the user edited without asking: they can
    // choose Redo on the meeting.
    if state.db().and_then(|db| Ok(db.summary_edited(meeting_id)?)).unwrap_or(false) {
        tracing::info!("summary has the user's edits; not replaced after the new transcript");
        return;
    }
    if let Some(p) = crate::cloud::provider_for(&state, crate::cloud::Task::Summary, None) {
        // Nothing is sent without approval: the meeting page offers to review it.
        if !crate::cloud::approved(&state, meeting_id, &p, crate::cloud::Task::Summary) {
            tracing::info!("summary waits for approval to send to {}", p.id);
            return;
        }
    } else if engine_path().is_none() || !matches!(active_model(&state), Ok(Some(_))) {
        return;
    }
    if let Err(e) = enqueue(app, meeting_id, SummaryOptions::default()) {
        tracing::warn!(error = %e, "could not queue summary");
    }
}

fn speaker_names(state: &AppState, meeting_id: &str) -> AppResult<std::collections::HashMap<String, String>> {
    Ok(state
        .db()?
        .speakers(meeting_id)?
        .into_iter()
        .map(|s| (s.id, s.display_name.filter(|n| !n.trim().is_empty()).unwrap_or(s.label)))
        .collect())
}

pub(crate) fn input(state: &AppState, meeting_id: &str) -> AppResult<(MeetingInput, String)> {
    let names = speaker_names(state, meeting_id)?;
    let me = crate::profile::self_label(state);
    let db = state.db()?;
    let meeting = db.get_meeting(meeting_id)?;
    let segments = db.transcript(meeting_id)?;
    drop(db);
    let mut me_spoke = false;
    let lines: Vec<TranscriptLine> = segments
        .into_iter()
        .filter(|s| !s.text.trim().is_empty())
        .map(|s| {
            // Without speaker labels, say only which side spoke.
            // Your own lines carry your profile name (or "You").
            let speaker = s.speaker_id.as_ref().and_then(|id| names.get(id).cloned()).unwrap_or_else(|| {
                if s.channel == "system" {
                    "Call".into()
                } else {
                    me_spoke = true;
                    me.clone()
                }
            });
            TranscriptLine { id: s.id, start_ms: s.start_ms, speaker, text: s.text }
        })
        .collect();
    let mut speakers: Vec<String> = names.into_values().collect();
    // Your name is a valid owner for what you said you'd do ("You" is not).
    if me_spoke && me != crate::profile::DEFAULT_SELF {
        speakers.push(me);
    }
    speakers.sort();
    speakers.dedup();
    let title = meeting.title.clone();
    // An automatic title says nothing about the meeting; showing it to the
    // model only invites it to copy the date back as the "title".
    let prompt_title = if is_auto_title(&meeting.title) { UNTITLED.to_string() } else { meeting.title };
    Ok((MeetingInput { meeting_id: meeting_id.into(), title: prompt_title, lines, speakers }, title))
}

/// The calendar invite as background for Wisp AI: the agenda and the names
/// of people invited or in the call who aren't speakers in the transcript.
pub(crate) fn background(state: &AppState, meeting_id: &str) -> Option<String> {
    let (agenda, names) = crate::calendar::summary_context(state, meeting_id);
    let mut out = String::new();
    if let Some(a) = agenda {
        out.push_str("Agenda from the invite:\n");
        out.push_str(&a);
        out.push('\n');
    }
    if !names.is_empty() {
        out.push_str("Also invited or in the call: ");
        out.push_str(&names.join(", "));
        out.push('\n');
    }
    (!out.is_empty()).then_some(out)
}

const UNTITLED: &str = "(untitled — write a title from what was discussed)";

fn is_auto_title(title: &str) -> bool {
    title.starts_with(AUTO_TITLE_PREFIX)
}

/// The generated title to save, if any: only over an automatic title, and
/// not when it merely repeats that title (or the placeholder).
fn title_to_save<'a>(old_title: &str, generated: &'a str) -> Option<&'a str> {
    let generated = generated.trim();
    if !is_auto_title(old_title) || generated.is_empty() {
        return None;
    }
    let norm = |s: &str| s.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
    let (old, new) = (norm(old_title), norm(generated));
    let repeats = old.contains(&new) || new.contains(&norm(old_title.trim_start_matches(AUTO_TITLE_PREFIX))) || new.contains("untitled");
    (!repeats).then_some(generated)
}

/// Runs one summary job. Returns the number of action items added.
pub fn run_job(app: &AppHandle, job: &Job, cancel: Arc<AtomicBool>, set_killer: &dyn Fn(Arc<dyn Fn() + Send + Sync>)) -> AppResult<usize> {
    let state = app.state::<AppState>();
    let options: SummaryOptions = serde_json::from_str(&job.options).unwrap_or_default();
    let cloud = crate::cloud::provider_for(&state, crate::cloud::Task::Summary, options.engine.as_deref());
    let (input, old_title) = input(&state, &job.meeting_id)?;
    if input.lines.is_empty() {
        return Err(AppError::msg("This meeting has no transcript yet. Transcribe it first."));
    }

    let emit = {
        let app = app.clone();
        let (meeting_id, job_id) = (job.meeting_id.clone(), job.id.clone());
        move |stage: &str, percent: i32, part: Option<(usize, usize)>| {
            let _ = app.emit(
                EVENT_PROGRESS,
                ProgressEvent {
                    meeting_id: meeting_id.clone(),
                    job_id: job_id.clone(),
                    stage: stage.into(),
                    percent: percent.clamp(0, 100),
                    part: part.map(|p| p.0),
                    parts: part.map(|p| p.1),
                },
            );
        }
    };
    emit("loading", 0, None);
    // Where it runs: (engine, provider, model id, model name, context, answer tokens).
    let (mut proc, provider, model_id, model_name, ctx_size, max_output_tokens) = match &cloud {
        Some(p) => {
            let backend = crate::cloud::backend(&state, crate::cloud::Task::Summary, p, std::slice::from_ref(&job.meeting_id))?;
            let name = format!("{} ({})", p.kind.label(), p.model());
            (crate::cloud::Engine::Cloud(Box::new(backend)), p.id.clone(), p.model(), name, crate::cloud::CLOUD_CTX, 4_000)
        }
        None => {
            let model = active_model(&state)?.ok_or_else(|| AppError::msg(NO_MODEL))?;
            let engine = engine_path().ok_or_else(|| AppError::msg(NO_ENGINE))?;
            let plan = plan(&state, &model)?;
            let mut proc = EngineProcess::spawn(&engine, crate::models::store(&state).path(&model), plan.settings).map_err(AppError::msg)?;
            let killer = proc.killer();
            set_killer(Arc::new(move || killer.kill()));
            let emit = emit.clone();
            proc.on_stage = Some(Box::new(move |stage, done, total| {
                if stage == "loading" {
                    emit("loading", (done * 100 / total.max(1)) as i32 / 10, None);
                }
            }));
            (crate::cloud::Engine::Local(proc), "local".to_string(), model.id.clone(), model.name.clone(), plan.settings.ctx_size, plan.max_output_tokens)
        }
    };
    if cancel.load(Ordering::Relaxed) {
        return Err(AppError::msg("cancelled"));
    }

    let language = options.language.clone().or_else(|| str_setting(&state, SETTING_LANGUAGE)).filter(|l| l != "auto");
    let opts = Options {
        template: options.template.clone().unwrap_or_else(|| "general".into()),
        custom_focus: options.custom_focus.clone(),
        // Your role and team guide Wisp AI on this computer; they are not
        // sent to cloud providers.
        reader: if provider == "local" { crate::profile::reader(&state) } else { None },
        language,
        ctx_size,
        max_output_tokens,
        provider: provider.clone(),
        model_id: model_id.clone(),
        // The calendar invite (agenda, other people's names) helps Wisp AI on
        // this computer; it is never sent to cloud providers.
        background: if provider == "local" { background(&state, &job.meeting_id) } else { None },
    };
    let mut progress = |stage: Stage, percent: i32| match stage {
        Stage::Preparing => emit("preparing", percent, None),
        Stage::Part { index, total } => emit("part", percent, Some((index, total))),
        Stage::Combining => emit("combining", percent, None),
        Stage::Checking => emit("checking", percent, None),
    };
    let result = harness::summarize(&mut proc, &input, &opts, &mut progress);
    if let crate::cloud::Engine::Cloud(c) = &proc {
        let outcome = if result.is_ok() { "summary saved" } else { "it failed; nothing was saved" };
        crate::cloud::log_sent(&state, crate::cloud::Task::Summary, Some(&job.meeting_id), c, outcome);
    }
    drop(proc);
    if cancel.load(Ordering::Relaxed) {
        return Err(AppError::msg("cancelled"));
    }
    let intel = result.map_err(|e| AppError::msg(e.to_string()))?;

    let mut db = state.db()?;
    let saved = save(&mut db, &job.meeting_id, &old_title, &intel, &provider, &model_id)?;
    // The real summary replaces the notes written during the meeting.
    crate::live_notes::clear(&job.meeting_id);
    if provider == "local" {
        db.log_privacy_event(
            "summarized_locally",
            Some(&job.meeting_id),
            Some(&format!(
                "{} with {} on this computer ({} part(s), {:.0}s); {} action item(s) added to the to-do list, {} decision(s); nothing left this device",
                intel.model_metadata.template,
                model_name,
                intel.model_metadata.chunks,
                intel.model_metadata.millis as f64 / 1000.0,
                saved.added_actions,
                intel.decisions.len()
            )),
        )?;
    }
    Ok(saved.added_actions)
}

/// Saves a checked summary; its action items join the to-do list (never over the user's edits).
pub(crate) fn save(
    db: &mut wisp_storage::Db,
    meeting_id: &str,
    old_title: &str,
    intel: &wisp_llm::intel::MeetingIntel,
    provider: &str,
    model_id: &str,
) -> AppResult<wisp_storage::IntelSaved> {
    let payload = serde_json::to_value(intel).map_err(|e| AppError::msg(e.to_string()))?;
    let decisions: Vec<AiDecision> = intel
        .decisions
        .iter()
        .map(|d| AiDecision { description: d.description.clone(), status: d.status.clone(), source_segment_ids: d.source_segment_ids.clone() })
        .collect();
    let actions: Vec<AiAction> = intel
        .action_items
        .iter()
        .map(|a| AiAction {
            title: a.title.clone(),
            owner: a.owner.clone(),
            due_date: a.due_date.clone(),
            source_segment_ids: a.source_segment_ids.clone(),
        })
        .collect();
    // A generated title replaces only the automatic one, never the user's.
    let new_title = title_to_save(old_title, &intel.title);
    Ok(db.save_intelligence(
        meeting_id,
        &payload,
        provider,
        model_id,
        &intel.model_metadata.prompt_version,
        &decisions,
        &actions,
        new_title,
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(size: u64) -> ModelSpec {
        let mut m = wisp_models::find("qwen3-4b-q4").unwrap();
        m.size_bytes = size;
        m
    }

    #[test]
    fn generated_titles_replace_only_automatic_titles_and_never_echo_them() {
        let auto = "Meeting — Fri 18 Dec, 12:55";
        assert_eq!(title_to_save(auto, "Beta launch and onboarding bugs"), Some("Beta launch and onboarding bugs"));
        assert_eq!(title_to_save("Weekly sync", "Beta launch"), None);
        assert_eq!(title_to_save(auto, "Fri 18 Dec, 12:55"), None);
        assert_eq!(title_to_save(auto, "Meeting — Fri 18 Dec, 12:55"), None);
        assert_eq!(title_to_save("Meeting — Wisp AI test", "Wisp AI test"), None);
        assert_eq!(title_to_save(auto, "Untitled meeting"), None);
        assert_eq!(title_to_save(auto, "  "), None);
    }

    #[test]
    fn context_shrinks_to_fit_memory_or_refuses() {
        let gb = 1024u64.pow(3);
        let m = spec(2_500_000_000);
        assert_eq!(fit_context(&m, 32768, 64 * gb, 64 * gb), Some(32768));
        assert_eq!(fit_context(&m, 32768, 8 * gb, 8 * gb), Some(16384));
        assert_eq!(fit_context(&m, 32768, 6 * gb, 6 * gb), Some(8192));
        assert_eq!(fit_context(&spec(9_000_000_000), 8192, 8 * gb, 8 * gb), None);
    }

    #[test]
    fn context_leaves_other_apps_their_memory() {
        let gb = 1024u64.pow(3);
        let m = spec(2_500_000_000);
        // 16 GB Mac with a call and a browser open: ~5 GB free.
        assert_eq!(fit_context(&m, 16384, 16 * gb, 5 * gb), Some(8192));
        // Almost nothing free: the smallest context, rather than refusing.
        assert_eq!(fit_context(&m, 16384, 16 * gb, gb), Some(4096));
        // Plenty free: what was asked for.
        assert_eq!(fit_context(&m, 16384, 16 * gb, 12 * gb), Some(16384));
    }

    #[test]
    fn battery_deferral_lets_run_now_jobs_through() {
        let job = |o: &str| Job {
            id: "j".into(),
            meeting_id: "m".into(),
            kind: JOB_KIND.into(),
            status: "queued".into(),
            attempts: 0,
            error: None,
            created_at: String::new(),
            updated_at: String::new(),
            replace_edits: false,
            options: o.into(),
        };
        assert!(may_start(&job("{}"), None));
        assert!(!may_start(&job("{}"), Some("battery")));
        assert!(may_start(&job(r#"{"runNow":true}"#), Some("battery")));
        assert!(!may_start(&job(r#"{"runNow":true}"#), Some("recording")));
    }
}
