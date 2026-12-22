//! Tauri IPC commands. Thin wrappers: logic lives in `recording.rs` and the
//! `wisp-*` crates. Keep names in sync with `src/services/ipc.ts`.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use wisp_audio::Source;
use wisp_storage::{
    ActionItem, ActionPatch, Decision, Job, Meeting, MeetingPatch, MeetingQuery, NewAction, Notes, Recording, Speaker,
    Summary, TranscriptSegment,
};

use crate::error::{AppError, AppResult};
use crate::recording::{self, RecordingStatus, EVENT_MEETINGS_CHANGED};
use crate::state::AppState;

// ---- meetings ----------------------------------------------------------------

#[tauri::command]
pub fn list_meetings(state: State<'_, AppState>, query: Option<MeetingQuery>) -> AppResult<Vec<Meeting>> {
    Ok(state.db()?.list_meetings(&query.unwrap_or_default())?)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingDetail {
    pub meeting: Meeting,
    pub recordings: Vec<Recording>,
    pub notes: Notes,
    pub actions: Vec<ActionItem>,
    pub transcript: Vec<TranscriptSegment>,
    pub speakers: Vec<Speaker>,
    /// The user corrected lines or named speakers (a re-run would replace them).
    pub transcript_edited: bool,
    pub transcription_job: Option<Job>,
    /// Language of the saved translation (ML-05), if any.
    pub translation_language: Option<String>,
    pub translation_job: Option<Job>,
}

#[tauri::command]
pub fn get_meeting(state: State<'_, AppState>, id: String) -> AppResult<MeetingDetail> {
    let db = state.db()?;
    let mut recordings = db.recordings_for(&id)?;
    // Never offer playback of audio that is gone (FR-26.3: never fabricate a recording).
    for r in recordings.iter_mut() {
        if r.retained && !std::path::Path::new(&r.path).exists() {
            r.retained = false;
        }
    }
    Ok(MeetingDetail {
        meeting: db.get_meeting(&id)?,
        recordings,
        notes: db.get_notes(&id)?,
        actions: db.list_actions(Some(&id))?,
        transcript: db.transcript(&id)?,
        speakers: db.speakers(&id)?,
        transcript_edited: db.transcript_has_user_changes(&id)?,
        transcription_job: db.latest_job(&id, crate::transcription::JOB_KIND)?,
        translation_language: db.translation_language(&id)?,
        translation_job: db.latest_job(&id, crate::translation::JOB_KIND)?,
    })
}

#[tauri::command]
pub fn update_meeting(app: AppHandle, state: State<'_, AppState>, id: String, patch: MeetingPatch) -> AppResult<Meeting> {
    let m = state.db()?.update_meeting(&id, &patch)?;
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(m)
}

#[tauri::command]
pub fn delete_meeting(app: AppHandle, state: State<'_, AppState>, id: String) -> AppResult<()> {
    if state.active()?.as_ref().map(|a| a.meeting_id == id).unwrap_or(false) {
        return Err(crate::error::AppError::msg("Stop the recording before deleting this meeting"));
    }
    // Stop any transcription or summary of it first.
    let _ = crate::transcription::cancel(&app, &id);
    let _ = crate::transcription::cancel_kind(&app, &id, crate::intelligence::JOB_KIND);
    let _ = crate::transcription::cancel_kind(&app, &id, crate::memory::JOB_KIND);
    let db = state.db()?;
    for path in db.delete_meeting(&id)? {
        if let Err(e) = std::fs::remove_file(&path) {
            if e.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(%path, error = %e, "could not delete audio file");
            }
        }
    }
    db.log_privacy_event("meeting_deleted", Some(&id), None)?;
    drop(db);
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    // Memory that came from it was invalidated with it (FR-17).
    crate::memory::changed(&app);
    Ok(())
}

#[tauri::command]
pub fn save_notes(app: AppHandle, state: State<'_, AppState>, meeting_id: String, body_md: String) -> AppResult<Notes> {
    let n = state.db()?.save_notes(&meeting_id, &body_md)?;
    crate::knowledge::touch(&app, &meeting_id);
    Ok(n)
}

/// Re-indexes the meeting an edited item belongs to (search by meaning).
fn reindex(app: &AppHandle, state: &AppState, kind: &str, id: &str) {
    if let Ok(Some(m)) = state.db().and_then(|db| Ok(db.meeting_of(kind, id)?)) {
        crate::knowledge::touch(app, &m);
    }
}

// ---- recording ---------------------------------------------------------------

#[tauri::command]
pub fn start_recording(app: AppHandle, title: Option<String>) -> AppResult<Meeting> {
    recording::start(&app, title)
}

#[tauri::command]
pub fn stop_recording(app: AppHandle) -> AppResult<Meeting> {
    recording::stop(&app)
}

#[tauri::command]
pub fn pause_recording(app: AppHandle) -> AppResult<RecordingStatus> {
    recording::set_paused(&app, true)
}

#[tauri::command]
pub fn resume_recording(app: AppHandle) -> AppResult<RecordingStatus> {
    recording::set_paused(&app, false)
}

#[tauri::command]
pub fn create_notes_meeting(app: AppHandle) -> AppResult<String> {
    recording::create_notes_meeting(&app)
}

#[tauri::command]
pub fn set_mic_muted(app: AppHandle, muted: bool) -> AppResult<RecordingStatus> {
    recording::set_mic_muted(&app, muted)
}

/// Whether Wisp can follow call apps' mute buttons here, and may already.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CallMuteAccess {
    pub supported: bool,
    pub allowed: bool,
}

#[tauri::command]
pub fn call_mute_access() -> CallMuteAccess {
    CallMuteAccess { supported: cfg!(target_os = "macos"), allowed: crate::call_mute::trusted(false) }
}

/// Asks macOS for Accessibility access (it shows its own prompt once).
#[tauri::command]
pub fn allow_call_mute() -> CallMuteAccess {
    let allowed = crate::call_mute::trusted(true);
    CallMuteAccess { supported: cfg!(target_os = "macos"), allowed }
}

#[tauri::command]
pub fn cancel_recording(app: AppHandle) -> AppResult<()> {
    recording::cancel(&app)
}

#[tauri::command]
pub fn recording_status(state: State<'_, AppState>) -> AppResult<RecordingStatus> {
    recording::status(&state)
}

#[tauri::command]
pub fn list_input_devices() -> AppResult<Vec<wisp_audio::InputDevice>> {
    Ok(wisp_audio::list_input_devices()?)
}

/// Meters the microphone or system audio without recording (FR-02.06).
#[tauri::command]
pub fn start_audio_test(app: AppHandle, source: Source, device_id: Option<String>) -> AppResult<wisp_audio::StreamInfo> {
    recording::start_audio_test(&app, source, device_id)
}

#[tauri::command]
pub fn stop_audio_test(state: State<'_, AppState>) {
    recording::stop_mic_test(&state);
}

#[tauri::command]
pub fn system_audio_support() -> wisp_audio::SystemAudioSupport {
    wisp_audio::system_audio_support()
}

/// Opens the operating system's privacy settings for a permission
/// (FR-02.08). Only fixed, known destinations can be opened.
#[tauri::command]
pub fn open_privacy_settings(pane: String) -> AppResult<()> {
    #[cfg(target_os = "macos")]
    let url = match pane.as_str() {
        "microphone" => "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone",
        "systemAudio" => "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture",
        "accessibility" => "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
        _ => return Err(crate::error::AppError::msg("unknown settings page")),
    };
    #[cfg(target_os = "windows")]
    let url = match pane.as_str() {
        "microphone" => "ms-settings:privacy-microphone",
        "systemAudio" => "ms-settings:sound",
        _ => return Err(crate::error::AppError::msg("unknown settings page")),
    };
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        #[cfg(target_os = "macos")]
        let mut cmd = std::process::Command::new("open");
        #[cfg(target_os = "windows")]
        let mut cmd = {
            let mut c = std::process::Command::new("cmd");
            c.args(["/C", "start", ""]);
            c
        };
        cmd.arg(url).spawn().map_err(|e| crate::error::AppError::msg(format!("could not open settings: {e}")))?;
        Ok(())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = pane;
        Err(crate::error::AppError::msg("Open your desktop's sound settings to check permissions."))
    }
}

// ---- launch at login (FR-01.06) ----------------------------------------------

#[tauri::command]
pub fn get_launch_at_login(app: AppHandle) -> AppResult<bool> {
    use tauri_plugin_autostart::ManagerExt;
    app.autolaunch().is_enabled().map_err(|e| crate::error::AppError::msg(e.to_string()))
}

#[tauri::command]
pub fn set_launch_at_login(app: AppHandle, enabled: bool) -> AppResult<bool> {
    use tauri_plugin_autostart::ManagerExt;
    let al = app.autolaunch();
    let r = if enabled { al.enable() } else { al.disable() };
    r.map_err(|e| crate::error::AppError::msg(format!("could not change launch at login: {e}")))?;
    al.is_enabled().map_err(|e| crate::error::AppError::msg(e.to_string()))
}

// ---- transcript editing and speakers (FR-06.08, FR-06.11) --------------------

#[tauri::command]
pub fn update_transcript_segment(app: AppHandle, state: State<'_, AppState>, segment_id: String, text: String) -> AppResult<TranscriptSegment> {
    let s = state.db()?.update_segment_text(&segment_id, &text)?;
    crate::knowledge::touch(&app, &s.meeting_id);
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(s)
}

#[tauri::command]
pub fn set_segment_speaker(app: AppHandle, state: State<'_, AppState>, segment_id: String, speaker_id: Option<String>) -> AppResult<()> {
    state.db()?.set_segment_speaker(&segment_id, speaker_id.as_deref())?;
    reindex(&app, &state, "segment", &segment_id);
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(())
}

#[tauri::command]
pub fn rename_speaker(app: AppHandle, state: State<'_, AppState>, speaker_id: String, name: String) -> AppResult<()> {
    let remember = voices_on(&state);
    let db = state.db()?;
    db.rename_speaker(&speaker_id, &name)?;
    // ADR 0014: the voice of someone the user names is remembered on this
    // computer, to name them in later meetings.
    if remember && !name.trim().is_empty() {
        db.remember_voice(&speaker_id)?;
    }
    drop(db);
    reindex(&app, &state, "speaker", &speaker_id);
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(())
}

fn voices_on(state: &AppState) -> bool {
    state
        .db()
        .ok()
        .and_then(|db| db.get_setting(crate::transcription::SETTING_RECOGNIZE_VOICES).ok().flatten())
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

/// A transcript from another app, pasted or read from a file, becomes a
/// meeting; its summary is queued. Returns the new meeting's id.
#[tauri::command]
pub async fn import_transcript(app: AppHandle, title: String, text: String) -> AppResult<String> {
    tauri::async_runtime::spawn_blocking(move || crate::import::import(&app, &title, &text))
        .await
        .map_err(|e| AppError::msg(e.to_string()))?
}

/// The user's choice for a meeting's recording once its transcript is ready:
/// keep it, or delete the audio now (the transcript and notes stay).
#[tauri::command]
pub fn set_audio_choice(app: AppHandle, state: State<'_, AppState>, meeting_id: String, keep: bool) -> AppResult<()> {
    let db = state.db()?;
    if !keep {
        crate::recording::delete_audio(&db, &meeting_id, "audio_deleted_by_user")?;
    }
    db.set_audio_choice(&meeting_id, if keep { "keep" } else { "delete" })?;
    drop(db);
    let _ = app.emit(crate::recording::EVENT_MEETINGS_CHANGED, ());
    Ok(())
}

/// Voices Wisp remembers (Settings → Privacy), names only.
#[tauri::command]
pub fn remembered_voices(state: State<'_, AppState>) -> AppResult<Vec<wisp_storage::voices::RememberedVoice>> {
    Ok(state.db()?.remembered_voices()?)
}

/// Forgets one remembered voice, or all of them when `id` is empty.
#[tauri::command]
pub fn forget_voice(state: State<'_, AppState>, id: String) -> AppResult<()> {
    let db = state.db()?;
    if id.is_empty() {
        db.forget_all_voices()?;
        db.log_privacy_event("voices_forgotten", None, Some("all"))?;
    } else {
        db.forget_voice(&id)?;
        db.log_privacy_event("voices_forgotten", None, Some("one"))?;
    }
    Ok(())
}

#[tauri::command]
pub fn merge_speakers(app: AppHandle, state: State<'_, AppState>, from: String, into: String) -> AppResult<()> {
    state.db()?.merge_speakers(&from, &into)?;
    reindex(&app, &state, "speaker", &into);
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(())
}

// ---- actions -----------------------------------------------------------------

#[tauri::command]
pub fn list_actions(state: State<'_, AppState>, meeting_id: Option<String>) -> AppResult<Vec<ActionItem>> {
    Ok(state.db()?.list_actions(meeting_id.as_deref())?)
}

#[tauri::command]
pub fn create_action(app: AppHandle, state: State<'_, AppState>, action: NewAction) -> AppResult<ActionItem> {
    let a = state.db()?.create_action(&action)?;
    if let Some(m) = &a.meeting_id {
        crate::knowledge::touch(&app, m);
    }
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(a)
}

#[tauri::command]
pub fn update_action(app: AppHandle, state: State<'_, AppState>, id: String, patch: ActionPatch) -> AppResult<ActionItem> {
    let a = state.db()?.update_action(&id, &patch)?;
    if let Some(m) = &a.meeting_id {
        crate::knowledge::touch(&app, m);
    }
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(a)
}

#[tauri::command]
pub fn delete_action(app: AppHandle, state: State<'_, AppState>, id: String) -> AppResult<()> {
    let meeting = state.db()?.meeting_of("action", &id)?;
    state.db()?.delete_action(&id)?;
    if let Some(m) = meeting {
        crate::knowledge::touch(&app, &m);
    }
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(())
}

// ---- settings & system -------------------------------------------------------

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> AppResult<serde_json::Map<String, serde_json::Value>> {
    Ok(state.db()?.all_settings()?)
}

#[tauri::command]
pub fn set_setting(state: State<'_, AppState>, key: String, value: serde_json::Value) -> AppResult<()> {
    state.db()?.set_setting(&key, &value)?;
    if key == recording::SETTING_RETENTION_DAYS {
        let n = recording::apply_retention(&state)?;
        if n > 0 {
            tracing::info!(deleted = n, "retention applied after settings change");
        }
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemInfo {
    pub os: String,
    pub os_version: String,
    pub arch: String,
    pub cpu: String,
    pub cpu_cores: usize,
    pub total_memory_bytes: u64,
    pub data_dir: String,
    pub free_disk_bytes: Option<u64>,
    pub app_version: String,
}

#[tauri::command]
pub fn system_info(app: AppHandle, state: State<'_, AppState>) -> SystemInfo {
    use sysinfo::{Disks, System};
    let mut sys = System::new();
    sys.refresh_memory();
    sys.refresh_cpu_all();
    let disks = Disks::new_with_refreshed_list();
    // The disk whose mount point is the longest prefix of the data dir.
    let free = disks
        .list()
        .iter()
        .filter(|d| state.data_dir.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| d.available_space());
    SystemInfo {
        os: System::name().unwrap_or_else(|| std::env::consts::OS.into()),
        os_version: System::os_version().unwrap_or_default(),
        arch: std::env::consts::ARCH.into(),
        cpu: sys.cpus().first().map(|c| c.brand().trim().to_string()).unwrap_or_default(),
        cpu_cores: sys.cpus().len(),
        total_memory_bytes: sys.total_memory(),
        data_dir: state.data_dir.to_string_lossy().into_owned(),
        free_disk_bytes: free,
        app_version: app.package_info().version.to_string(),
    }
}

/// The global record shortcut as registered at startup.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutInfo {
    pub label: String,
    /// False when another app already owns the combination.
    pub registered: bool,
}

#[tauri::command]
pub fn shortcut_info(info: State<'_, ShortcutInfo>) -> ShortcutInfo {
    info.inner().clone()
}

// ---- speech models -----------------------------------------------------------

#[tauri::command]
pub fn list_models(app: AppHandle) -> AppResult<Vec<crate::models::ModelInfo>> {
    crate::models::list(&app)
}

/// Starts a user-requested download; progress arrives as `models://progress`.
#[tauri::command]
pub fn download_model(app: AppHandle, id: String) -> AppResult<()> {
    crate::models::download(&app, &id)
}

#[tauri::command]
pub fn cancel_model_download(app: AppHandle, id: String) -> AppResult<()> {
    crate::models::cancel(&app, &id)
}

#[tauri::command]
pub fn delete_model(app: AppHandle, id: String) -> AppResult<()> {
    crate::models::delete(&app, &id)
}

#[tauri::command]
pub fn select_model(state: State<'_, AppState>, id: String) -> AppResult<()> {
    let spec = wisp_models::find(&id).map_err(|e| crate::error::AppError::msg(e.to_string()))?;
    let key = if spec.kind == "llm" { crate::intelligence::SETTING_MODEL } else { crate::models::SETTING_SPEECH_MODEL };
    state.db()?.set_setting(key, &serde_json::Value::String(id))?;
    Ok(())
}

// ---- meeting intelligence ------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntelligenceView {
    pub summary: Option<Summary>,
    pub decisions: Vec<Decision>,
    pub job: Option<Job>,
    /// Why a queued summary is waiting: "recording" or "battery".
    pub waiting: Option<String>,
    /// Translated summary, decision and action texts by key (see
    /// `Db::intel_sources`), only those still matching their original.
    pub translation: Option<IntelTranslation>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntelTranslation {
    pub language: String,
    pub items: std::collections::HashMap<String, String>,
}

#[tauri::command]
pub fn get_intelligence(app: AppHandle, meeting_id: String) -> AppResult<IntelligenceView> {
    let state = app.state::<AppState>();
    let db = state.db()?;
    let summary = db.latest_summary(&meeting_id)?;
    let decisions = db.decisions(&meeting_id)?;
    let job = db.latest_job(&meeting_id, crate::intelligence::JOB_KIND)?;
    let translation = match db.translation_language(&meeting_id)? {
        Some(language) => Some(IntelTranslation { language, items: db.intel_translations(&meeting_id)? }),
        None => None,
    };
    drop(db);
    let waiting = match &job {
        Some(j) if j.status == "queued" => {
            let d = crate::intelligence::deferral(&app);
            (!crate::intelligence::may_start(j, d)).then(|| d.unwrap_or_default().to_string())
        }
        _ => None,
    };
    Ok(IntelligenceView { summary, decisions, job, waiting, translation })
}

#[tauri::command]
pub fn summarize_meeting(app: AppHandle, meeting_id: String, options: Option<crate::intelligence::SummaryOptions>) -> AppResult<Job> {
    let state = app.state::<AppState>();
    if state.active()?.as_ref().is_some_and(|a| a.meeting_id == meeting_id) {
        return Err(crate::error::AppError::msg("Stop the recording before summarizing it"));
    }
    if crate::intelligence::active_model(&state)?.is_none() {
        return Err(crate::error::AppError::msg(crate::intelligence::NO_MODEL));
    }
    if crate::intelligence::engine_path().is_none() {
        return Err(crate::error::AppError::msg(crate::intelligence::NO_ENGINE));
    }
    let job = crate::intelligence::enqueue(&app, &meeting_id, options.unwrap_or_default())?;
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(job)
}

#[tauri::command]
pub fn cancel_summary(app: AppHandle, meeting_id: String) -> AppResult<()> {
    crate::transcription::cancel_kind(&app, &meeting_id, crate::intelligence::JOB_KIND)?;
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(())
}

#[tauri::command]
pub fn set_decision_status(app: AppHandle, state: State<'_, AppState>, id: String, status: String) -> AppResult<()> {
    state.db()?.set_decision_status(&id, &status)?;
    reindex(&app, &state, "decision", &id);
    Ok(())
}

/// Notes Wisp AI wrote from the live transcript during the recording.
#[tauri::command]
pub fn live_notes(meeting_id: String) -> Option<crate::live_notes::LiveNotes> {
    crate::live_notes::get(&meeting_id)
}

/// Saves the user's edits to a summary (overview, topics, notes).
#[tauri::command]
pub fn edit_summary(app: AppHandle, state: State<'_, AppState>, id: String, payload: serde_json::Value) -> AppResult<()> {
    let meeting = state.db()?.edit_summary(&id, payload)?;
    crate::knowledge::touch(&app, &meeting);
    Ok(())
}

/// A meeting's summary history, newest (current) first.
#[tauri::command]
pub fn summary_versions(state: State<'_, AppState>, meeting_id: String) -> AppResult<Vec<wisp_storage::SummaryVersion>> {
    Ok(state.db()?.summary_versions(&meeting_id)?)
}

/// One summary from the history, to read.
#[tauri::command]
pub fn summary_version(state: State<'_, AppState>, id: String) -> AppResult<wisp_storage::Summary> {
    state.db()?.summary(&id)?.ok_or_else(|| AppError::msg("That version is gone."))
}

/// Makes an older summary current again; the one it replaces stays in the history.
#[tauri::command]
pub fn restore_summary(app: AppHandle, state: State<'_, AppState>, id: String) -> AppResult<()> {
    let meeting = state.db()?.restore_summary(&id)?;
    crate::knowledge::touch(&app, &meeting);
    Ok(())
}

#[tauri::command]
pub fn delete_decision(app: AppHandle, state: State<'_, AppState>, id: String) -> AppResult<()> {
    let meeting = state.db()?.meeting_of("decision", &id)?;
    state.db()?.delete_decision(&id)?;
    if let Some(m) = meeting {
        crate::knowledge::touch(&app, &m);
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub focus: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiInfo {
    pub engine_available: bool,
    /// GPU acceleration this build can use ("Metal") or none (CPU only).
    pub gpu: Option<&'static str>,
    pub on_battery: Option<bool>,
    pub cpu_threads: usize,
    pub templates: Vec<TemplateInfo>,
    /// Context the active model would get with the current profile.
    pub context_tokens: Option<u32>,
    pub plan_error: Option<String>,
    /// Whether live notes are on when the user hasn't chosen (enough memory).
    pub live_notes_default: bool,
}

#[tauri::command]
pub fn ai_info(state: State<'_, AppState>) -> AppResult<AiInfo> {
    let (context_tokens, plan_error) = match crate::intelligence::active_model(&state)? {
        Some(m) => match crate::intelligence::plan(&state, &m) {
            Ok(p) => (Some(p.settings.ctx_size), None),
            Err(e) => (None, Some(e.to_string())),
        },
        None => (None, None),
    };
    Ok(AiInfo {
        engine_available: crate::intelligence::engine_path().is_some(),
        gpu: cfg!(target_os = "macos").then_some("Metal"),
        on_battery: crate::power::on_battery(),
        cpu_threads: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4),
        templates: wisp_llm::prompts::TEMPLATES.iter().map(|t| TemplateInfo { id: t.0, name: t.1, focus: t.2 }).collect(),
        context_tokens,
        plan_error,
        live_notes_default: crate::live_notes::default_on(),
    })
}

// ---- transcription -----------------------------------------------------------

#[tauri::command]
pub fn transcribe_meeting(app: AppHandle, meeting_id: String, replace_edits: Option<bool>) -> AppResult<Job> {
    let state = app.state::<AppState>();
    if state.active()?.as_ref().is_some_and(|a| a.meeting_id == meeting_id) {
        return Err(crate::error::AppError::msg("Stop the recording before transcribing it"));
    }
    // Never silently overwrite what the user corrected.
    if !replace_edits.unwrap_or(false) && state.db()?.transcript_has_user_changes(&meeting_id)? {
        return Err(crate::error::AppError::msg(
            "This transcript has your corrections or speaker names. Confirm to replace them with a new transcript.",
        ));
    }
    crate::transcription::enqueue(&app, &meeting_id, replace_edits.unwrap_or(false))
}

#[tauri::command]
pub fn cancel_transcription(app: AppHandle, meeting_id: String) -> AppResult<()> {
    crate::transcription::cancel(&app, &meeting_id)
}

// ---- exports (FR-20) -----------------------------------------------------------

#[tauri::command]
pub fn export_info(app: AppHandle, meeting_id: String) -> AppResult<crate::export::ExportInfo> {
    crate::export::info(&app, &meeting_id)
}

#[tauri::command]
pub async fn export_meeting(
    app: AppHandle,
    meeting_id: String,
    request: crate::export::ExportRequest,
) -> AppResult<crate::export::ExportResult> {
    crate::export::run(app, meeting_id, request).await
}

#[tauri::command]
pub fn cancel_export() {
    crate::export::cancel();
}

/// Shows an exported file in Finder / Explorer / the file manager.
#[tauri::command]
pub fn reveal_in_folder(exported: State<'_, crate::export::Exported>, path: String) -> AppResult<()> {
    let p = std::path::PathBuf::from(&path);
    // Only files Wisp itself exported this session.
    let known = exported.0.lock().map(|e| e.contains(&p)).unwrap_or(false);
    if !known || !p.exists() {
        return Err(crate::error::AppError::msg("That file is no longer there"));
    }
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg("-R").arg(&p).spawn();
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("explorer").arg(format!("/select,{}", p.display())).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(p.parent().unwrap_or(&p)).spawn();
    r.map(|_| ()).map_err(|e| crate::error::AppError::msg(format!("could not open the folder: {e}")))
}

// ---- meeting detection (FR-04 / FR-05.01–04) -----------------------------------

#[tauri::command]
pub fn detection_status(app: AppHandle) -> crate::detection::DetectionStatus {
    crate::detection::status(&app)
}

/// Shows the call prompt with a sample call, to see what it looks like.
#[tauri::command]
pub fn detection_preview(app: AppHandle) {
    crate::detection::preview(&app);
}

#[tauri::command]
pub fn answer_detection(app: AppHandle, answer: crate::detection::machine::Answer) -> AppResult<()> {
    crate::detection::answer(&app, answer)
}

/// Every app Wisp can detect, for the allow and block lists in Settings.
#[tauri::command]
pub fn detection_apps() -> Vec<crate::detection::machine::CallApp> {
    crate::detection::probe::known_apps()
}

/// Icons of the call apps on this computer (PNG bytes by app key). Read once,
/// off the UI thread.
#[tauri::command]
pub async fn call_app_icons() -> AppResult<std::collections::HashMap<String, Vec<u8>>> {
    tauri::async_runtime::spawn_blocking(|| crate::app_icons::call_app_icons().clone())
        .await
        .map_err(|e| AppError::msg(e.to_string()))
}

// ---- translation (ML-05) -------------------------------------------------------

#[tauri::command]
pub fn translate_meeting(app: AppHandle, meeting_id: String, language: String, run_now: Option<bool>, engine: Option<String>) -> AppResult<Job> {
    let job = crate::translation::enqueue(&app, &meeting_id, &language, run_now.unwrap_or(false), engine)?;
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(job)
}

#[tauri::command]
pub fn cancel_translation(app: AppHandle, meeting_id: String) -> AppResult<()> {
    crate::transcription::cancel_kind(&app, &meeting_id, crate::translation::JOB_KIND)?;
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(())
}

#[tauri::command]
pub fn clear_translation(app: AppHandle, state: State<'_, AppState>, meeting_id: String) -> AppResult<()> {
    state.db()?.clear_translation(&meeting_id)?;
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(())
}

// ---- search (FR-15) -------------------------------------------------------------

/// Keyword search, plus search by meaning when the search model is
/// installed. Async so the query engine never blocks the UI thread.
#[tauri::command]
pub async fn search(app: AppHandle, query: wisp_storage::SearchQuery) -> AppResult<crate::knowledge::SearchResults> {
    tauri::async_runtime::spawn_blocking(move || crate::knowledge::search(&app, &query))
        .await
        .map_err(|e| AppError::msg(e.to_string()))?
}

/// Ask AI (FR-16): a cited answer from the user's meetings, made on this
/// computer.
#[tauri::command]
pub async fn ask(app: AppHandle, request: crate::knowledge::AskRequest) -> AppResult<crate::knowledge::AskResult> {
    tauri::async_runtime::spawn_blocking(move || crate::knowledge::ask(&app, &request))
        .await
        .map_err(|e| AppError::msg(e.to_string()))?
}

#[tauri::command]
pub fn search_status(app: AppHandle) -> AppResult<crate::knowledge::SearchStatus> {
    crate::knowledge::status(&app)
}

// ---- memory (FR-17) and preparation (FR-18) -------------------------------------

#[tauri::command]
pub fn memory_overview(app: AppHandle) -> AppResult<crate::memory::MemoryOverview> {
    crate::memory::overview(&app)
}

#[tauri::command]
pub fn create_memory(app: AppHandle, state: State<'_, AppState>, entry: wisp_storage::NewMemory) -> AppResult<wisp_storage::MemoryEntry> {
    let e = state.db()?.create_memory(&entry)?;
    crate::memory::changed(&app);
    Ok(e)
}

#[tauri::command]
pub fn update_memory(app: AppHandle, state: State<'_, AppState>, id: String, patch: wisp_storage::MemoryPatch) -> AppResult<wisp_storage::MemoryEntry> {
    let e = state.db()?.update_memory(&id, &patch)?;
    crate::memory::changed(&app);
    Ok(e)
}

#[tauri::command]
pub fn delete_memory(app: AppHandle, state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.db()?.delete_memory(&id)?;
    crate::memory::changed(&app);
    Ok(())
}

#[tauri::command]
pub fn clear_memory(app: AppHandle, state: State<'_, AppState>) -> AppResult<usize> {
    let db = state.db()?;
    let n = db.clear_memory()?;
    db.log_privacy_event("memory_cleared", None, Some(&format!("{n} memory entr(ies) deleted")))?;
    drop(db);
    crate::memory::changed(&app);
    Ok(n)
}

#[tauri::command]
pub fn known_people(state: State<'_, AppState>) -> AppResult<Vec<String>> {
    Ok(state.db()?.known_people(12)?)
}

/// A preparation brief from the user's own meetings; Wisp AI runs on this
/// computer.
#[tauri::command]
pub async fn prepare_brief(app: AppHandle, request: crate::prep::PrepRequest) -> AppResult<crate::prep::PrepBrief> {
    tauri::async_runtime::spawn_blocking(move || crate::prep::prepare(&app, &request))
        .await
        .map_err(|e| AppError::msg(e.to_string()))?
}

/// Settings → About → Open-source licenses (bundled with the app).
#[tauri::command]
pub fn third_party_notices(app: AppHandle) -> AppResult<String> {
    let path = app
        .path()
        .resolve("THIRD_PARTY_NOTICES.md", tauri::path::BaseDirectory::Resource)
        .map_err(|e| crate::error::AppError::msg(e.to_string()))?;
    std::fs::read_to_string(path).map_err(|_| crate::error::AppError::msg("The license list isn't included in this build."))
}

/// Settings → Privacy: encryption at rest.
#[tauri::command]
pub fn encryption_status(app: AppHandle) -> AppResult<crate::vault::EncryptionStatus> {
    crate::vault::status(&app)
}

/// Whether Wisp started locked out of its data (and why).
#[tauri::command]
pub async fn lock_status(app: AppHandle) -> Option<crate::vault::Locked> {
    // Startup may still be waiting for the keychain (a prompt the user answers).
    let _ = tauri::async_runtime::spawn_blocking(|| {
        while !crate::READY.load(std::sync::atomic::Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    })
    .await;
    app.try_state::<crate::vault::Locked>().map(|l| l.inner().clone())
}

/// The locked screen: unlock with the recovery key, then restart.
#[tauri::command]
pub fn unlock_with_recovery_key(app: AppHandle, key: String) -> AppResult<()> {
    if app.try_state::<crate::vault::Locked>().is_none() {
        return Err(AppError::msg("Wisp isn't locked"));
    }
    let default = app.path().app_data_dir().map_err(|e| AppError::msg(e.to_string()))?;
    let dir = crate::location::current(&default);
    crate::vault::recover(&dir, &key).map_err(AppError::msg)?;
    tracing::info!("unlocked with the recovery key; restarting");
    app.restart()
}

/// Settings → Privacy: the recovery key, shown when the user asks for it.
#[tauri::command]
pub fn recovery_key(state: State<'_, AppState>) -> AppResult<String> {
    let key = wisp_crypto::installed().ok_or_else(|| AppError::msg("Encryption isn't set up"))?;
    if let Ok(db) = state.db() {
        let _ = db.log_privacy_event("recovery_key_shown", None, None);
    }
    Ok(crate::vault::format_recovery_key(key))
}

// ---- cloud AI and handoff (PRD §27, final build) ------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudView {
    pub settings: crate::cloud::CloudSettings,
    /// Provider ids with a key saved in the keychain.
    pub keys: Vec<String>,
}

fn cloud_view(state: &AppState) -> CloudView {
    let settings = crate::cloud::settings(state);
    let keys = settings.providers.iter().filter(|p| crate::cloud::has_key(&p.id)).map(|p| p.id.clone()).collect();
    CloudView { settings, keys }
}

#[tauri::command]
pub async fn cloud_settings(app: AppHandle) -> AppResult<CloudView> {
    tauri::async_runtime::spawn_blocking(move || Ok(cloud_view(&app.state::<AppState>())))
        .await
        .map_err(|e| AppError::msg(e.to_string()))?
}

#[tauri::command]
pub async fn save_cloud_settings(app: AppHandle, settings: crate::cloud::CloudSettings) -> AppResult<CloudView> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        crate::cloud::save_settings(&state, settings)?;
        Ok(cloud_view(&state))
    })
    .await
    .map_err(|e| AppError::msg(e.to_string()))?
}

#[tauri::command]
pub async fn set_provider_key(app: AppHandle, provider: String, key: String) -> AppResult<CloudView> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        crate::cloud::set_key(&state, &provider, &key)?;
        Ok(cloud_view(&state))
    })
    .await
    .map_err(|e| AppError::msg(e.to_string()))?
}

/// Checks a provider's key by listing its models (sends no meeting data).
#[tauri::command]
pub async fn test_provider(app: AppHandle, provider: String) -> AppResult<Vec<String>> {
    tauri::async_runtime::spawn_blocking(move || crate::cloud::test(&app.state::<AppState>(), &provider))
        .await
        .map_err(|e| AppError::msg(e.to_string()))?
}

#[tauri::command]
pub async fn cloud_preview(app: AppHandle, task: crate::cloud::Task, provider: String, meeting_ids: Vec<String>) -> AppResult<crate::cloud::Preview> {
    tauri::async_runtime::spawn_blocking(move || crate::cloud::preview(&app, task, &provider, &meeting_ids))
        .await
        .map_err(|e| AppError::msg(e.to_string()))?
}

#[tauri::command]
pub fn cloud_approve(state: State<'_, AppState>, task: crate::cloud::Task, provider: String, meeting_ids: Vec<String>) -> AppResult<()> {
    crate::cloud::approve(&state, &meeting_ids, &provider, task)
}

#[tauri::command]
pub fn cloud_forget_approvals(state: State<'_, AppState>) -> AppResult<usize> {
    crate::cloud::forget_approvals(&state)
}

#[tauri::command]
pub async fn handoff_prompt(app: AppHandle, meeting_id: String, template: Option<String>, language: Option<String>) -> AppResult<crate::handoff::HandoffPrompt> {
    tauri::async_runtime::spawn_blocking(move || crate::handoff::prompt(&app, &meeting_id, template, language))
        .await
        .map_err(|e| AppError::msg(e.to_string()))?
}

#[tauri::command]
pub async fn handoff_import(app: AppHandle, meeting_id: String, template: Option<String>, language: Option<String>, answer: String) -> AppResult<usize> {
    tauri::async_runtime::spawn_blocking(move || crate::handoff::import(&app, &meeting_id, template, language, &answer))
        .await
        .map_err(|e| AppError::msg(e.to_string()))?
}

// ---- MCP server settings (PRD §27) -----------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpInfo {
    pub settings: crate::mcp::McpSettings,
    /// The program and argument an AI app runs to start Wisp's MCP server.
    pub command: String,
    pub args: Vec<String>,
    pub shared: Vec<String>,
}

fn mcp_info_of(state: &AppState) -> AppResult<McpInfo> {
    let db = state.db()?;
    Ok(McpInfo {
        settings: crate::mcp::settings(&db),
        command: crate::mcp::command(),
        args: vec![crate::mcp::ARG.to_string()],
        shared: crate::mcp::shared_ids(&db),
    })
}

#[tauri::command]
pub fn mcp_info(state: State<'_, AppState>) -> AppResult<McpInfo> {
    mcp_info_of(&state)
}

#[tauri::command]
pub fn save_mcp_settings(state: State<'_, AppState>, settings: crate::mcp::McpSettings) -> AppResult<McpInfo> {
    crate::mcp::save_settings(&*state.db()?, &settings)?;
    mcp_info_of(&state)
}

#[tauri::command]
pub fn set_meeting_shared(state: State<'_, AppState>, meeting_id: String, shared: bool) -> AppResult<McpInfo> {
    {
        let db = state.db()?;
        db.get_meeting(&meeting_id)?;
        crate::mcp::set_shared(&db, &meeting_id, shared)?;
    }
    mcp_info_of(&state)
}

// ---- Continue with ChatGPT (PRD §27) --------------------------------------------------

#[tauri::command]
pub async fn chatgpt_status(app: AppHandle) -> AppResult<crate::chatgpt::Status> {
    tauri::async_runtime::spawn_blocking(move || Ok(crate::chatgpt::status(&app.state::<AppState>())))
        .await
        .map_err(|e| AppError::msg(e.to_string()))?
}

/// Opens the browser to sign in and waits (up to five minutes) for it to finish.
#[tauri::command]
pub async fn chatgpt_sign_in(app: AppHandle) -> AppResult<crate::chatgpt::Status> {
    tauri::async_runtime::spawn_blocking(move || crate::chatgpt::sign_in(&app.state::<AppState>()))
        .await
        .map_err(|e| AppError::msg(e.to_string()))?
}

/// Returns whether ChatGPT confirmed the session ended.
#[tauri::command]
pub async fn chatgpt_sign_out(app: AppHandle) -> AppResult<bool> {
    tauri::async_runtime::spawn_blocking(move || crate::chatgpt::sign_out(&app.state::<AppState>()))
        .await
        .map_err(|e| AppError::msg(e.to_string()))?
}

#[tauri::command]
pub async fn chatgpt_welcomed(app: AppHandle) -> AppResult<()> {
    tauri::async_runtime::spawn_blocking(move || crate::chatgpt::mark_welcomed(&app.state::<AppState>()))
        .await
        .map_err(|e| AppError::msg(e.to_string()))?
}

/// Opens ChatGPT's usage settings in the browser.
#[tauri::command]
pub fn chatgpt_manage_usage() -> AppResult<()> {
    crate::chatgpt::manage_usage()
}

// ---- your profile (local only) ---------------------------------------------------------

#[tauri::command]
pub fn get_profile(state: State<'_, AppState>) -> crate::profile::UserProfile {
    crate::profile::get(&state)
}

#[tauri::command]
pub fn save_profile(app: AppHandle, profile: crate::profile::UserProfile) -> AppResult<crate::profile::UserProfile> {
    let saved = crate::profile::save(&app.state::<AppState>(), profile)?;
    // Transcripts and exports show the new name.
    let _ = app.emit(crate::recording::EVENT_MEETINGS_CHANGED, ());
    Ok(saved)
}

// ---- app updates ---------------------------------------------------------------------------

#[tauri::command]
pub fn update_status(app: AppHandle) -> crate::updates::UpdateStatus {
    crate::updates::status(&app)
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> AppResult<crate::updates::UpdateStatus> {
    crate::updates::check(app, true).await
}

#[tauri::command]
pub async fn update_install(app: AppHandle) -> AppResult<()> {
    crate::updates::install(app).await
}

#[tauri::command]
pub fn update_set_options(app: AppHandle, check_daily: Option<bool>, auto_install: Option<bool>) -> AppResult<crate::updates::UpdateStatus> {
    crate::updates::set_options(&app, check_daily, auto_install)
}

// ---- calendars (read-only) -----------------------------------------------------------------

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| crate::error::AppError::msg(e.to_string()))?
}

#[tauri::command]
pub fn calendar_status(state: State<'_, AppState>) -> crate::calendar::CalendarStatus {
    crate::calendar::status(&state)
}

/// `kind`: `system` (macOS Calendar), `google` or `microsoft`. Waits for the
/// permission prompt or the browser sign-in.
#[tauri::command]
pub async fn calendar_connect(app: AppHandle, kind: String) -> AppResult<crate::calendar::CalendarStatus> {
    blocking(move || match kind.as_str() {
        "system" => crate::calendar::connect_system(&app),
        other => crate::calendar::sign_in(&app, other),
    })
    .await
}

#[tauri::command]
pub async fn calendar_add_link(app: AppHandle, name: String, url: String) -> AppResult<crate::calendar::CalendarStatus> {
    blocking(move || crate::calendar::add_link(&app, &name, &url)).await
}

#[tauri::command]
pub async fn calendar_remove(app: AppHandle, id: String) -> AppResult<crate::calendar::CalendarStatus> {
    blocking(move || crate::calendar::remove(&app, &id)).await
}

#[tauri::command]
pub async fn calendar_set_enabled(app: AppHandle, id: String, enabled: bool) -> AppResult<crate::calendar::CalendarStatus> {
    blocking(move || crate::calendar::set_enabled(&app, &id, enabled)).await
}

#[tauri::command]
pub async fn calendar_sync(app: AppHandle) -> AppResult<crate::calendar::CalendarStatus> {
    blocking(move || {
        crate::calendar::sync(&app, None);
        Ok(crate::calendar::status(&app.state::<AppState>()))
    })
    .await
}

#[tauri::command]
pub fn calendar_upcoming(state: State<'_, AppState>, days: Option<i64>) -> AppResult<Vec<crate::calendar::Upcoming>> {
    crate::calendar::upcoming(&state, days.unwrap_or(2))
}

/// Your own Google/Microsoft app registration, for builds without one built in.
#[tauri::command]
pub fn calendar_set_app(state: State<'_, AppState>, kind: String, client_id: String, client_secret: Option<String>) -> AppResult<crate::calendar::CalendarStatus> {
    crate::calendar::set_app(&state, &kind, &client_id, client_secret.as_deref())
}

#[tauri::command]
pub fn calendar_clear_app(state: State<'_, AppState>, kind: String) -> AppResult<crate::calendar::CalendarStatus> {
    crate::calendar::clear_app(&state, &kind)
}

#[tauri::command]
pub fn calendar_open_guide(page: String) -> AppResult<()> {
    crate::calendar::open_guide(&page)
}

/// Shows Wisp's own data folder in Finder / Explorer (Settings → Storage).
#[tauri::command]
pub fn reveal_data_folder(state: State<'_, AppState>) -> AppResult<()> {
    let p = state.data_dir.clone();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(&p).spawn();
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("explorer").arg(&p).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(&p).spawn();
    r.map(|_| ()).map_err(|e| AppError::msg(format!("could not open the folder: {e}")))
}

/// Opens one of Wisp's own fixed web pages in the browser (About Wisp).
/// Only these names are accepted; pages never pass a URL.
#[tauri::command]
pub fn open_website(site: String) -> AppResult<()> {
    let url = match site.as_str() {
        "designvalue" => "https://designvalue.co",
        "github" => "https://github.com/designvalue/wisp",
        _ => return Err(AppError::msg("unknown page")),
    };
    crate::calendar::open_in_browser(url).map_err(AppError::msg)
}

#[tauri::command]
pub fn calendar_join(state: State<'_, AppState>, id: String) -> AppResult<()> {
    crate::calendar::join(&state, &id)
}

/// Attendee names from the meeting's calendar event, to offer when naming speakers.
#[tauri::command]
pub fn calendar_attendee_hints(state: State<'_, AppState>, meeting_id: String) -> AppResult<Vec<String>> {
    crate::calendar::attendee_hints(&state, &meeting_id)
}

/// Everyone in a meeting: its speakers, people the call app showed, and the
/// calendar invite (with its agenda).
#[tauri::command]
pub fn meeting_people(state: State<'_, AppState>, meeting_id: String) -> AppResult<crate::calendar::MeetingPeople> {
    crate::calendar::meeting_people(&state, &meeting_id)
}

// ---- sign in with the system password (ADR 0011) -------------------------------------------

#[tauri::command]
pub fn app_lock_status(app: AppHandle) -> crate::applock::AppLockStatus {
    crate::applock::status(&app)
}

/// Asks for Touch ID or the Mac password, then opens Wisp.
#[tauri::command]
pub async fn app_unlock(app: AppHandle) -> AppResult<crate::applock::AppLockStatus> {
    blocking(move || crate::applock::unlock(&app)).await
}

/// Turns sign-in on or off (asks for the password either way).
#[tauri::command]
pub async fn app_lock_set(app: AppHandle, enabled: bool) -> AppResult<crate::applock::AppLockStatus> {
    blocking(move || crate::applock::set_enabled(&app, enabled)).await
}

/// Signs out: Wisp shows the sign-in screen until Touch ID or the password.
#[tauri::command]
pub fn app_sign_out(app: AppHandle) -> AppResult<crate::applock::AppLockStatus> {
    crate::applock::sign_out(&app)
}

// ---- spaces: groups of meetings -------------------------------------------------------------

/// The space new recordings go to: the one picked in the sidebar ("all" or
/// a space that's gone means My Space).
pub const CURRENT_SPACE: &str = "spaces.current";

#[tauri::command]
pub fn list_spaces(state: State<'_, AppState>) -> AppResult<Vec<wisp_storage::Space>> {
    Ok(state.db()?.list_spaces()?)
}

#[tauri::command]
pub fn create_space(app: AppHandle, state: State<'_, AppState>, name: String) -> AppResult<wisp_storage::Space> {
    let s = state.db()?.create_space(&name)?;
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(s)
}

#[tauri::command]
pub fn rename_space(app: AppHandle, state: State<'_, AppState>, id: String, name: String) -> AppResult<()> {
    state.db()?.rename_space(&id, &name)?;
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(())
}

/// Deletes a space; its meetings move to My Space.
#[tauri::command]
pub fn delete_space(app: AppHandle, state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.db()?.delete_space(&id)?;
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(())
}

#[tauri::command]
pub fn move_to_space(app: AppHandle, state: State<'_, AppState>, meeting_ids: Vec<String>, space_id: String) -> AppResult<()> {
    state.db()?.move_meetings_to_space(&meeting_ids, &space_id)?;
    let _ = app.emit(EVENT_MEETINGS_CHANGED, ());
    Ok(())
}

// ---- data location (ADR 0012) ---------------------------------------------------------------

#[tauri::command]
pub fn data_location(app: AppHandle) -> AppResult<crate::location::DataLocation> {
    crate::location::status(&app)
}

/// Opens a folder picker (or takes the default folder) and checks it; the
/// page never sends a path. `None` when the picker was cancelled.
#[tauri::command]
pub async fn data_location_choose(app: AppHandle, use_default: bool) -> AppResult<Option<crate::location::MovePlan>> {
    blocking(move || {
        let picked = if use_default {
            Some(app.path().app_data_dir().map_err(|e| AppError::msg(e.to_string()))?)
        } else {
            use tauri_plugin_dialog::DialogExt;
            app.dialog()
                .file()
                .set_title("Choose where Wisp keeps your meetings")
                .blocking_pick_folder()
                .and_then(|f| f.into_path().ok())
        };
        picked.map(|p| crate::location::plan(&app, p)).transpose()
    })
    .await
}

/// Moves the data to (or switches to) the folder last chosen, then restarts.
#[tauri::command]
pub fn data_location_apply(app: AppHandle) -> AppResult<()> {
    crate::location::apply(&app)
}

/// Locked screen: the chosen folder is missing; use the default folder.
#[tauri::command]
pub fn data_location_reset(app: AppHandle) -> AppResult<()> {
    if app.try_state::<crate::vault::Locked>().map(|l| l.location_missing) != Some(true) {
        return Err(AppError::msg("Wisp's data folder is available."));
    }
    crate::location::reset(&app)
}

// ---- moving to another computer ------------------------------------------

#[tauri::command]
pub fn backup_overview(app: AppHandle) -> AppResult<crate::backup::Overview> {
    crate::backup::overview(&app)
}

#[tauri::command]
pub async fn backup_export(app: AppHandle, password: String, include_models: bool) -> AppResult<crate::backup::ExportResult> {
    crate::backup::export(app, password, include_models).await
}

#[tauri::command]
pub fn backup_cancel() {
    crate::backup::cancel()
}

#[tauri::command]
pub async fn backup_choose(app: AppHandle) -> AppResult<Option<crate::backup::BackupFile>> {
    crate::backup::choose(app).await
}

#[tauri::command]
pub async fn backup_unlock(app: AppHandle, password: String) -> AppResult<crate::backup::Unlocked> {
    crate::backup::unlock(app, password).await
}

#[tauri::command]
pub async fn backup_import(app: AppHandle) -> AppResult<()> {
    crate::backup::import(app).await
}

#[tauri::command]
pub fn backup_discard(app: AppHandle) {
    crate::backup::discard(&app)
}

/// The floating recording widget was clicked.
#[tauri::command]
pub fn widget_open(app: AppHandle) {
    crate::widget::open_main(&app)
}
