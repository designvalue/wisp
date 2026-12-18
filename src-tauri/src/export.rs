//! Meeting exports (FR-20 / PRD §26). Builds a `wisp_export::MeetingExport`
//! from the database and writes the chosen files off the UI thread, with
//! progress events and cancel. Everything happens on this computer.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use wisp_export::model::{self as ex, MeetingExport, Options};
use wisp_export::{Item, Progress};
use wisp_storage::Db;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub const EVENT_PROGRESS: &str = "export://progress";

static RUNNING: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportRequest {
    pub items: Vec<Item>,
    #[serde(default)]
    pub options: Options,
    /// Suggested file name for the save dialog. Where to write is always
    /// chosen by the user in a dialog that Wisp opens itself; the page never
    /// names a path.
    pub suggested_name: String,
    /// Label of the file-type filter in the dialog, e.g. "PDF".
    #[serde(default)]
    pub filter_name: String,
    /// Package everything into one ZIP (always, when there is more than one item).
    #[serde(default)]
    pub zip: bool,
    /// The "complete meeting" package: `items` is ignored and Wisp includes
    /// everything it has, with the recording in `audio` format if given.
    #[serde(default)]
    pub complete: bool,
    #[serde(default)]
    pub audio: Option<wisp_export::Format>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub files: Vec<String>,
    pub skipped: Vec<String>,
    /// The user closed the save dialog; nothing was written.
    pub cancelled: bool,
}

/// Files Wisp has exported this session: the only paths "Show in folder"
/// will open.
#[derive(Default)]
pub struct Exported(pub std::sync::Mutex<Vec<PathBuf>>);

/// Only letters, digits and a few separators; no folders.
fn safe_file_name(name: &str, ext: &str) -> String {
    let stem: String = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .chars()
        .map(|c| if c.is_alphanumeric() || " -_.()".contains(c) { c } else { '-' })
        .collect();
    let stem = stem.trim_matches(|c: char| c == '.' || c.is_whitespace());
    let stem = stem.strip_suffix(&format!(".{ext}")).unwrap_or(stem);
    format!("{}.{ext}", if stem.is_empty() { "Wisp export" } else { stem })
}

/// Asks the user where to save (a native dialog opened by Wisp, not the
/// page). The chosen file always gets the export's extension.
fn choose_path(app: &AppHandle, req: &ExportRequest, ext: &str) -> Option<PathBuf> {
    use tauri_plugin_dialog::DialogExt;
    let label = if req.filter_name.trim().is_empty() { ext.to_uppercase() } else { req.filter_name.trim().chars().take(40).collect() };
    let picked = app
        .dialog()
        .file()
        .set_title("Export meeting")
        .set_file_name(safe_file_name(&req.suggested_name, ext))
        .add_filter(label, &[ext])
        .blocking_save_file()?;
    let mut path = picked.into_path().ok()?;
    if path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case(ext)) != Some(true) {
        let mut name = path.file_name()?.to_os_string();
        name.push(format!(".{ext}"));
        path.set_file_name(name);
    }
    Some(path)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportProgress {
    pub meeting_id: String,
    pub done: usize,
    pub total: usize,
    pub label: String,
}

/// What the Export dialog needs to know before the user chooses.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportInfo {
    pub has_transcript: bool,
    pub has_summary: bool,
    pub has_actions: bool,
    pub has_notes: bool,
    pub has_audio: bool,
    /// Kept audio files (microphone, system): two means "separate tracks" gives two files.
    pub audio_tracks: usize,
    pub translation_language: Option<String>,
    /// The summary, decisions or actions are translated too.
    pub has_intel_translation: bool,
    /// Suggested file name stem, safe on every OS.
    pub base_name: String,
}

fn date_label(started_at: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(started_at)
        .map(|d| d.with_timezone(&chrono::Local).format("%a %-d %b %Y, %H:%M").to_string())
        .unwrap_or_else(|_| started_at.to_string())
}


/// Same naming as the app (`makeNameOf`): a detected speaker, else the
/// channel when the meeting has more than one. Never invents a name.
pub fn build(db: &Db, meeting_id: &str, app_version: &str) -> AppResult<MeetingExport> {
    let meeting = db.get_meeting(meeting_id)?;
    let speakers = db.speakers(meeting_id)?;
    let segs = db.transcript(meeting_id)?;
    let multi_channel = segs.iter().map(|s| s.channel.as_str()).collect::<std::collections::HashSet<_>>().len() > 1;
    // Your own (microphone) lines carry your profile name, or "You".
    let me = crate::profile::self_label_in(db);
    let channel_label = |c: &str| match c {
        "microphone" => me.clone(),
        "system" => "Call".to_string(),
        "combined" => "Mixed".to_string(),
        other => other.to_string(),
    };
    let name = |s: &wisp_storage::TranscriptSegment| -> Option<String> {
        s.speaker_id
            .as_deref()
            .and_then(|id| speakers.iter().find(|sp| sp.id == id))
            .map(|sp| sp.display_name.as_deref().map(str::trim).filter(|n| !n.is_empty()).unwrap_or(&sp.label).to_string())
            .or_else(|| {
                multi_channel.then(|| channel_label(&s.channel))
            })
    };
    let lines = segs
        .iter()
        .map(|s| ex::Line {
            id: s.id.clone(),
            start_ms: s.start_ms,
            end_ms: s.end_ms,
            speaker: name(s),
            channel: s.channel.clone(),
            language: s.language.clone(),
            text: s.text.clone(),
            translated: s.translated_text.clone(),
            edited: s.edited,
            overlap: s.overlap,
            confidence: s.confidence.map(|c| c as f32),
        })
        .collect();
    let intel = db
        .latest_summary(meeting_id)?
        .and_then(|s| serde_json::from_value::<ex::Intel>(s.payload).ok());
    // Only translations that still match their original (see Db::intel_sources).
    let mut tr = db.intel_translations(meeting_id)?;
    let decisions = db
        .decisions(meeting_id)?
        .into_iter()
        .map(|d| ex::Decision {
            translated: tr.remove(&format!("decision.{}", d.id)),
            description: d.description,
            status: d.status,
            source_segment_ids: d.source_segment_ids,
        })
        .collect();
    let actions = db
        .list_actions(Some(meeting_id))?
        .into_iter()
        .map(|a| ex::Action {
            translated_title: tr.remove(&format!("action.{}", a.id)),
            title: a.title,
            owner: a.owner,
            due: a.due_date,
            status: a.status,
            origin: a.origin,
            confirmed: a.confirmed,
            source_segment_ids: a.source_segment_ids,
        })
        .collect();
    let recordings = db
        .recordings_for(meeting_id)?
        .into_iter()
        .map(|r| {
            let path = PathBuf::from(&r.path);
            ex::Recording { retained: r.retained && path.is_file(), channel: r.channel, path }
        })
        .collect();
    Ok(MeetingExport {
        id: meeting.id,
        title: meeting.title,
        date_label: date_label(&meeting.started_at),
        started_at: meeting.started_at,
        duration_ms: meeting.duration_ms,
        lines,
        translation_language: db.translation_language(meeting_id)?,
        intel,
        decisions,
        actions,
        notes_md: db.get_notes(meeting_id)?.body_md,
        recordings,
        app_version: app_version.to_string(),
        // What is left: summary, topics, blockers, questions, follow-ups.
        intel_translations: tr,
        recorded_by: {
            let p = crate::profile::load(db);
            (!p.name.is_empty()).then(|| if p.email.is_empty() { p.name } else { format!("{} <{}>", p.name, p.email) })
        },
    })
}

fn guard_not_recording(app: &AppHandle, meeting_id: &str) -> AppResult<()> {
    if app.state::<AppState>().active()?.as_ref().is_some_and(|a| a.meeting_id == meeting_id) {
        return Err(AppError::msg("Stop the recording before exporting it"));
    }
    Ok(())
}

pub fn info(app: &AppHandle, meeting_id: &str) -> AppResult<ExportInfo> {
    let m = build(&*app.state::<AppState>().db()?, meeting_id, "")?;
    Ok(ExportInfo {
        has_transcript: !m.lines.is_empty(),
        has_summary: m.intel.is_some() || !m.decisions.is_empty(),
        has_actions: !m.actions.is_empty(),
        has_notes: !m.notes_md.trim().is_empty(),
        has_audio: wisp_export::has_audio(&m),
        audio_tracks: m.recordings.iter().filter(|r| r.retained).count(),
        translation_language: (m.has_translation() || m.has_intel_translation()).then(|| m.translation_language.clone()).flatten(),
        has_intel_translation: m.has_intel_translation(),
        base_name: ex::safe_name(&m.title),
    })
}

pub async fn run(app: AppHandle, meeting_id: String, req: ExportRequest) -> AppResult<ExportResult> {
    guard_not_recording(&app, &meeting_id)?;
    if req.items.is_empty() && !req.complete {
        return Err(AppError::msg("Choose something to export"));
    }
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err(AppError::msg("Another export is still running"));
    }
    CANCEL.store(false, Ordering::SeqCst);
    let version = app.package_info().version.to_string();
    let app2 = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || -> AppResult<ExportResult> {
        let as_zip = req.complete || req.zip || req.items.len() > 1;
        let ext = if as_zip { "zip" } else { req.items[0].format.ext() };
        let Some(path) = choose_path(&app2, &req, ext) else {
            return Ok(ExportResult { files: vec![], skipped: vec![], cancelled: true });
        };
        let m = build(&*app2.state::<AppState>().db()?, &meeting_id, &version)?;
        let mut req = req;
        if req.complete {
            req.items = wisp_export::complete_items(&m, req.audio.filter(|_| wisp_export::has_audio(&m)));
            req.zip = true;
        }
        let emit = |done: usize, total: usize, label: &str| {
            let _ = app2.emit(EVENT_PROGRESS, ExportProgress { meeting_id: meeting_id.clone(), done, total, label: label.to_string() });
        };
        let result = if req.zip || req.items.len() > 1 {
            let mut on_step = |d: usize, t: usize, l: &str| emit(d, t, l);
            let report = wisp_export::write_zip(&m, &req.items, &req.options, &path, Progress { on_step: &mut on_step, cancel: &CANCEL })
                .map_err(|e| AppError::msg(e.to_string()))?;
            ExportResult { files: vec![path.display().to_string()], skipped: report.skipped, cancelled: false }
        } else {
            let item = req.items[0];
            emit(0, 1, &wisp_export::file_name(&m, &item));
            let files = wisp_export::write_file(&m, &item, &req.options, &path, &CANCEL).map_err(|e| AppError::msg(e.to_string()))?;
            ExportResult { files: files.iter().map(|p| p.display().to_string()).collect(), skipped: vec![], cancelled: false }
        };
        emit(1, 1, "");
        // Privacy log: what left Wisp's own storage, never the content.
        let detail = serde_json::json!({ "items": req.items, "zip": req.zip || req.items.len() > 1, "complete": req.complete }).to_string();
        let _ = app2.state::<AppState>().db()?.log_privacy_event("exported", Some(&meeting_id), Some(&detail));
        if let Ok(mut done) = app2.state::<Exported>().0.lock() {
            done.extend(result.files.iter().map(PathBuf::from));
        }
        Ok(result)
    })
    .await
    .map_err(|e| AppError::msg(format!("Export stopped unexpectedly: {e}")));
    RUNNING.store(false, Ordering::SeqCst);
    res?
}

pub fn cancel() {
    CANCEL.store(true, Ordering::SeqCst);
}
