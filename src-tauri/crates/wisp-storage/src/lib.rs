//! Local persistence for Wisp (SQLite, bundled).
//!
//! All data stays on the device. The schema lives in `schema.sql` and is
//! applied through numbered migrations tracked in `PRAGMA user_version`.
//! See `docs/DATABASE.md`.

use std::path::Path;

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

mod migrations;
mod calendar;
mod memory;
pub mod encryption;
mod semantic;
mod spaces;
pub mod voices;
pub mod callnames;
pub use calendar::{CalendarEvent, MeetingInvite};
pub use spaces::{Space, MY_SPACE};
pub use memory::{MemoryEntry, MemoryPatch, MemorySource, MemorySuggestion, NewMemory, MEMORY_KINDS};

pub use semantic::{merge_hits, Passage, PassageHit, MAX_SEARCH_DISTANCE, SEARCH_DIMS};

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid value: {0}")]
    Invalid(String),
    #[error("invalid stored data: {0}")]
    Json(#[from] serde_json::Error),
    /// The database is encrypted and the key given doesn't open it.
    #[error("the database can't be opened with this key")]
    WrongKey,
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, StorageError>;

fn now() -> String {
    Utc::now().to_rfc3339()
}

fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

// ---------------------------------------------------------------------------
// Models
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Meeting {
    pub id: String,
    pub title: String,
    pub status: String,
    pub source: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub duration_ms: i64,
    pub favorite: bool,
    pub archived: bool,
    pub folder: Option<String>,
    /// The space it's in; `None` is My Space.
    pub space_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    /// Open (not completed/cancelled) to-dos from this meeting: the user's
    /// and Wisp AI's. Matches the global Actions list.
    pub open_actions: i64,
    /// Work Wisp is doing on it now or has queued: "transcribe", "summarize"
    /// or "translate" (the running one first). Background indexing doesn't count.
    pub working: Option<String>,
    /// What the user chose for the recording once the transcript was ready:
    /// "keep" or "delete"; `None` until asked.
    pub audio_choice: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Recording {
    pub id: String,
    pub meeting_id: String,
    pub channel: String,
    pub path: String,
    pub format: String,
    pub sample_rate: i64,
    pub channels: i64,
    pub duration_ms: i64,
    pub bytes: i64,
    pub device_name: Option<String>,
    pub retained: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NewRecording {
    pub meeting_id: String,
    pub channel: String,
    pub path: String,
    pub format: String,
    pub sample_rate: i64,
    pub channels: i64,
    pub device_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ActionItem {
    pub id: String,
    pub meeting_id: Option<String>,
    pub meeting_title: Option<String>,
    pub title: String,
    pub owner: Option<String>,
    pub due_date: Option<String>,
    pub status: String,
    pub origin: String,
    pub confirmed: bool,
    pub source_segment_ids: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewAction {
    pub meeting_id: Option<String>,
    pub title: String,
    pub owner: Option<String>,
    pub due_date: Option<String>,
}

/// Partial update. `None` leaves a field unchanged; for nullable fields,
/// `Some(None)` clears the value.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionPatch {
    pub title: Option<String>,
    #[serde(default, with = "double_option")]
    pub owner: Option<Option<String>>,
    #[serde(default, with = "double_option")]
    pub due_date: Option<Option<String>>,
    pub status: Option<String>,
    pub confirmed: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingPatch {
    pub title: Option<String>,
    pub favorite: Option<bool>,
    pub archived: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingQuery {
    #[serde(default)]
    pub include_archived: bool,
    #[serde(default)]
    pub favorites_only: bool,
    /// Case-insensitive match on title and notes.
    pub search: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Notes {
    pub meeting_id: String,
    pub body_md: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptSegment {
    pub id: String,
    pub meeting_id: String,
    pub speaker_id: Option<String>,
    pub channel: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub language: Option<String>,
    pub text: String,
    pub translated_text: Option<String>,
    pub confidence: Option<f64>,
    pub overlap: bool,
    pub model_revision: Option<String>,
    pub edited: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Speaker {
    pub id: String,
    pub meeting_id: String,
    /// "Speaker 1", "Speaker 2"… until the user names them.
    pub label: String,
    pub display_name: Option<String>,
    pub channel: String,
    pub position: i64,
    /// The name was set by Wisp (a remembered voice, ADR 0014, or the call
    /// app showing them talking), not typed.
    pub recognized: bool,
    /// Where a name Wisp set came from: "voice" or "call".
    pub name_source: Option<String>,
    /// Speaker detection made a voiceprint for it, so its name can be remembered.
    pub has_voice: bool,
}

/// A speaker found by diarization, referenced from `NewSegment::speaker`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NewSpeaker {
    pub key: String,
    pub channel: String,
    /// Voiceprint from speaker detection (ADR 0014).
    #[serde(default)]
    pub voice: Option<Vec<f32>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NewSegment {
    pub channel: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub language: Option<String>,
    pub text: String,
    pub confidence: Option<f64>,
    /// `NewSpeaker::key` of the speaker, when diarization ran.
    #[serde(default)]
    pub speaker: Option<String>,
    /// Two speakers overlap here, so attribution is uncertain.
    #[serde(default)]
    pub overlap: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: String,
    pub meeting_id: String,
    pub kind: String,
    pub status: String,
    pub attempts: i64,
    pub error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    /// The user confirmed that this run may replace their corrections.
    pub replace_edits: bool,
    /// Kind-specific options as JSON (e.g. AI template and language).
    pub options: String,
}

/// One AI result for a meeting: the full validated schema (PRD §10.1).
/// One entry in a meeting's summary history (newest first), without the text.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SummaryVersion {
    pub id: String,
    pub created_at: String,
    pub provider: String,
    pub model_id: String,
    /// The meeting type it was written for ("general", "standup", …).
    pub template: Option<String>,
    /// The user edited this version.
    pub edited: bool,
    /// Brought back from an older version (its `created_at` is when).
    pub restored_from: Option<String>,
    /// The one shown on the Summary tab.
    pub current: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub id: String,
    pub meeting_id: String,
    pub schema_version: String,
    pub payload: serde_json::Value,
    pub provider: String,
    pub model_id: String,
    pub prompt_version: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    pub id: String,
    pub meeting_id: String,
    pub description: String,
    /// "confirmed" (agreed in the meeting) or "suggested" (proposed only).
    pub status: String,
    pub origin: String,
    pub source_segment_ids: Vec<String>,
    pub created_at: String,
}

/// A suggested action from the AI, with its evidence.
#[derive(Debug, Clone, Default)]
pub struct AiAction {
    pub title: String,
    pub owner: Option<String>,
    pub due_date: Option<String>,
    pub source_segment_ids: Vec<String>,
}

/// A decision from the AI, with its evidence.
#[derive(Debug, Clone, Default)]
pub struct AiDecision {
    pub description: String,
    pub status: String,
    pub source_segment_ids: Vec<String>,
}

/// What saving an AI result changed.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct IntelSaved {
    pub summary_id: String,
    /// Action items added to the to-do list.
    pub added_actions: usize,
    pub skipped_duplicates: usize,
    pub title_updated: bool,
}

fn normalized_words(s: &str) -> std::collections::HashSet<String> {
    s.split(|c: char| c.is_whitespace() || c.is_ascii_punctuation())
        .filter(|w| !w.is_empty())
        .map(|w| w.to_lowercase())
        .collect()
}

/// Replaces a meeting's AI decisions (the user's own stay).
fn replace_ai_decisions(tx: &rusqlite::Transaction, meeting_id: &str, decisions: &[AiDecision], ts: &str) -> Result<()> {
    tx.execute("DELETE FROM decisions WHERE meeting_id = ?1 AND origin = 'ai'", [meeting_id])?;
    for d in decisions {
        let status = if d.status == "confirmed" { "confirmed" } else { "suggested" };
        tx.execute(
            "INSERT INTO decisions (id, meeting_id, description, status, origin, source_segment_ids, created_at)
             VALUES (?1, ?2, ?3, ?4, 'ai', ?5, ?6)",
            params![new_id(), meeting_id, d.description, status, serde_json::to_string(&d.source_segment_ids)?, ts],
        )?;
    }
    Ok(())
}

/// Same task in other words: ≥ 75 % of distinct content words shared, so
/// "Fix the Windows crash" ≈ "Fix Windows crash" ≠ "Fix Linux crash".
pub fn similar_titles(a: &str, b: &str) -> bool {
    const STOP: &[&str] = &["the", "a", "an", "to", "of", "for", "and", "on", "in", "by", "with", "at", "is", "be"];
    let strip = |s: std::collections::HashSet<String>| -> std::collections::HashSet<String> {
        s.into_iter().filter(|w| !STOP.contains(&w.as_str())).collect()
    };
    let (a, b) = (strip(normalized_words(a)), strip(normalized_words(b)));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let (small, large) = if a.len() <= b.len() { (&a, &b) } else { (&b, &a) };
    (small.len() >= 2 && small.is_subset(large)) || a.intersection(&b).count() * 4 >= a.union(&b).count() * 3
}

pub const JOB_STATUSES: [&str; 5] = ["queued", "running", "succeeded", "failed", "cancelled"];

pub const ACTION_STATUSES: [&str; 5] = ["open", "in_progress", "completed", "blocked", "cancelled"];
/// One keyword-search result (FR-15.01).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    /// line, title, notes, summary, action, decision or translation.
    pub kind: String,
    pub meeting_id: String,
    pub meeting_title: String,
    pub started_at: String,
    /// The line, action, decision or summary id (a key for `translation`).
    pub ref_id: String,
    /// Where a transcript line starts.
    pub start_ms: Option<i64>,
    /// A short window of the text around the first match.
    pub snippet: String,
    /// Matched ranges in `snippet`, in UTF-16 code units for the UI.
    pub highlights: Vec<[usize; 2]>,
    /// "words" (keyword index), "meaning" (search model) or "both".
    #[serde(default = "words")]
    pub matched: String,
}

fn words() -> String {
    "words".into()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchQuery {
    pub text: String,
    /// Only this meeting.
    pub meeting_id: Option<String>,
    /// RFC 3339 bounds on the meeting start.
    pub from: Option<String>,
    pub to: Option<String>,
    pub include_archived: bool,
    pub limit: Option<usize>,
}

/// How a meeting began; matches the `meetings.source` CHECK constraint.
/// `auto` = started by meeting detection (FR-04).
pub const SOURCE_MANUAL: &str = "manual";
pub const SOURCE_AUTO: &str = "auto";
pub const SOURCE_IMPORT: &str = "import";
pub const MEETING_SOURCES: [&str; 3] = [SOURCE_MANUAL, SOURCE_AUTO, SOURCE_IMPORT];

pub const MEETING_STATUSES: [&str; 7] = [
    "recording",
    "paused",
    "processing",
    "completed",
    "failed",
    "cancelled",
    "recovered",
];

/// Serde helper so the frontend can distinguish "leave unchanged" (field
/// absent) from "clear" (field = null).
mod double_option {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(v: &Option<Option<String>>, s: S) -> Result<S::Ok, S::Error> {
        v.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<String>>, D::Error> {
        Option::<String>::deserialize(d).map(Some)
    }
}

// ---------------------------------------------------------------------------
// Database
// ---------------------------------------------------------------------------

pub struct Db {
    conn: Connection,
}

const MEETING_COLUMNS: &str = "m.id, m.title, m.status, m.source, m.started_at, m.ended_at, \
     m.duration_ms, m.favorite, m.archived, m.folder, m.created_at, m.updated_at, \
     (SELECT COUNT(*) FROM action_items a WHERE a.meeting_id = m.id \
        AND a.confirmed = 1 AND a.status NOT IN ('completed', 'cancelled')) AS open_actions, m.space_id, \
     (SELECT j.kind FROM processing_jobs j WHERE j.meeting_id = m.id AND j.status IN ('queued', 'running') \
        AND j.kind IN ('transcribe', 'summarize', 'translate') \
      ORDER BY j.status = 'running' DESC, j.created_at LIMIT 1) AS working, m.audio_choice";

const ACTION_COLUMNS: &str = "a.id, a.meeting_id, m.title, a.title, a.owner, a.due_date, a.status, \
     a.origin, a.confirmed, a.source_segment_ids, a.created_at, a.updated_at";

fn meeting_from_row(r: &Row<'_>) -> rusqlite::Result<Meeting> {
    Ok(Meeting {
        id: r.get(0)?,
        title: r.get(1)?,
        status: r.get(2)?,
        source: r.get(3)?,
        started_at: r.get(4)?,
        ended_at: r.get(5)?,
        duration_ms: r.get(6)?,
        favorite: r.get(7)?,
        archived: r.get(8)?,
        folder: r.get(9)?,
        created_at: r.get(10)?,
        updated_at: r.get(11)?,
        open_actions: r.get(12)?,
        space_id: r.get(13)?,
        working: r.get(14)?,
        audio_choice: r.get(15)?,
    })
}

fn recording_from_row(r: &Row<'_>) -> rusqlite::Result<Recording> {
    Ok(Recording {
        id: r.get(0)?,
        meeting_id: r.get(1)?,
        channel: r.get(2)?,
        path: r.get(3)?,
        format: r.get(4)?,
        sample_rate: r.get(5)?,
        channels: r.get(6)?,
        duration_ms: r.get(7)?,
        bytes: r.get(8)?,
        device_name: r.get(9)?,
        retained: r.get(10)?,
        created_at: r.get(11)?,
    })
}

fn action_from_row(r: &Row<'_>) -> rusqlite::Result<ActionItem> {
    let ids: String = r.get(9)?;
    Ok(ActionItem {
        id: r.get(0)?,
        meeting_id: r.get(1)?,
        meeting_title: r.get(2)?,
        title: r.get(3)?,
        owner: r.get(4)?,
        due_date: r.get(5)?,
        status: r.get(6)?,
        origin: r.get(7)?,
        confirmed: r.get(8)?,
        source_segment_ids: serde_json::from_str(&ids).unwrap_or_default(),
        created_at: r.get(10)?,
        updated_at: r.get(11)?,
    })
}

fn check_status(value: &str, allowed: &[&str]) -> Result<()> {
    if allowed.contains(&value) {
        Ok(())
    } else {
        Err(StorageError::Invalid(format!("status '{value}'")))
    }
}

impl Db {
    /// Opens (or creates) the database at `path`, encrypted with `key`
    /// (SQLCipher, raw 256-bit key). A plaintext database must be converted
    /// with [`encryption::encrypt_in_place`] first.
    pub fn open(path: &Path, key: &[u8; 32]) -> Result<Self> {
        semantic::register_vec();
        let conn = encryption::open_keyed(path, key)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        semantic::register_vec();
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        migrations::run(&conn)?;
        Ok(Self { conn })
    }

    pub fn schema_version(&self) -> Result<i64> {
        Ok(self.conn.query_row("PRAGMA user_version", [], |r| r.get(0))?)
    }

    // ---- meetings ---------------------------------------------------------

    /// How many meetings there are.
    pub fn meeting_count(&self) -> Result<i64> {
        Ok(self.conn.query_row("SELECT count(*) FROM meetings", [], |r| r.get(0))?)
    }

    pub fn create_meeting(&self, title: &str, source: &str, status: &str) -> Result<Meeting> {
        check_status(status, &MEETING_STATUSES)?;
        check_status(source, &MEETING_SOURCES)?;
        let id = new_id();
        let ts = now();
        self.conn.execute(
            "INSERT INTO meetings (id, title, status, source, started_at, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?5)",
            params![id, title, status, source, ts],
        )?;
        self.get_meeting(&id)
    }

    pub fn get_meeting(&self, id: &str) -> Result<Meeting> {
        self.conn
            .query_row(
                &format!("SELECT {MEETING_COLUMNS} FROM meetings m WHERE m.id = ?1"),
                [id],
                meeting_from_row,
            )
            .optional()?
            .ok_or_else(|| StorageError::NotFound(format!("meeting {id}")))
    }

    pub fn list_meetings(&self, q: &MeetingQuery) -> Result<Vec<Meeting>> {
        let mut sql = format!(
            "SELECT {MEETING_COLUMNS} FROM meetings m LEFT JOIN notes n ON n.meeting_id = m.id WHERE 1 = 1"
        );
        if !q.include_archived {
            sql.push_str(" AND m.archived = 0");
        }
        if q.favorites_only {
            sql.push_str(" AND m.favorite = 1");
        }
        let pattern = q
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("%{}%", s.replace('%', "\\%").replace('_', "\\_")));
        if pattern.is_some() {
            sql.push_str(
                " AND (m.title LIKE ?1 ESCAPE '\\' OR IFNULL(n.body_md, '') LIKE ?1 ESCAPE '\\')",
            );
        }
        sql.push_str(" ORDER BY m.started_at DESC");
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = match pattern {
            Some(p) => stmt.query_map([p], meeting_from_row)?.collect::<rusqlite::Result<Vec<_>>>()?,
            None => stmt.query_map([], meeting_from_row)?.collect::<rusqlite::Result<Vec<_>>>()?,
        };
        Ok(rows)
    }

    pub fn update_meeting(&self, id: &str, patch: &MeetingPatch) -> Result<Meeting> {
        let ts = now();
        if let Some(title) = &patch.title {
            let title = title.trim();
            if title.is_empty() {
                return Err(StorageError::Invalid("title cannot be empty".into()));
            }
            self.conn.execute(
                "UPDATE meetings SET title = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, title, ts],
            )?;
        }
        if let Some(fav) = patch.favorite {
            self.conn.execute(
                "UPDATE meetings SET favorite = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, fav, ts],
            )?;
        }
        if let Some(arch) = patch.archived {
            self.conn.execute(
                "UPDATE meetings SET archived = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, arch, ts],
            )?;
        }
        self.get_meeting(id)
    }

    pub fn set_meeting_status(&self, id: &str, status: &str) -> Result<()> {
        check_status(status, &MEETING_STATUSES)?;
        let n = self.conn.execute(
            "UPDATE meetings SET status = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, status, now()],
        )?;
        if n == 0 {
            return Err(StorageError::NotFound(format!("meeting {id}")));
        }
        Ok(())
    }

    /// Records the user's keep/delete choice for a meeting's recording.
    pub fn set_audio_choice(&self, id: &str, choice: &str) -> Result<()> {
        check_status(choice, &["keep", "delete"])?;
        self.conn.execute("UPDATE meetings SET audio_choice = ?2 WHERE id = ?1", params![id, choice])?;
        Ok(())
    }

    pub fn finish_meeting(&self, id: &str, status: &str, duration_ms: i64) -> Result<Meeting> {
        check_status(status, &MEETING_STATUSES)?;
        let ts = now();
        self.conn.execute(
            "UPDATE meetings SET status = ?2, ended_at = ?3, duration_ms = ?4, updated_at = ?3 WHERE id = ?1",
            params![id, status, ts, duration_ms],
        )?;
        self.get_meeting(id)
    }

    /// Deletes the meeting and every row it owns. Returns the audio file paths
    /// the caller must remove from disk.
    pub fn delete_meeting(&self, id: &str) -> Result<Vec<String>> {
        let paths = self
            .recordings_for(id)?
            .into_iter()
            .map(|r| r.path)
            .collect::<Vec<_>>();
        let n = self.conn.execute("DELETE FROM meetings WHERE id = ?1", [id])?;
        if n == 0 {
            return Err(StorageError::NotFound(format!("meeting {id}")));
        }
        Ok(paths)
    }

    /// Meetings left in `recording`/`paused` state, e.g. after a crash.
    pub fn interrupted_meetings(&self) -> Result<Vec<Meeting>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {MEETING_COLUMNS} FROM meetings m WHERE m.status IN ('recording', 'paused')"
        ))?;
        let rows = stmt.query_map([], meeting_from_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    // ---- recordings -------------------------------------------------------

    pub fn add_recording(&self, rec: &NewRecording) -> Result<Recording> {
        let id = new_id();
        self.conn.execute(
            "INSERT INTO recordings (id, meeting_id, channel, path, format, sample_rate, channels, device_name, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                id,
                rec.meeting_id,
                rec.channel,
                rec.path,
                rec.format,
                rec.sample_rate,
                rec.channels,
                rec.device_name,
                now()
            ],
        )?;
        Ok(self.conn.query_row(
            "SELECT id, meeting_id, channel, path, format, sample_rate, channels, duration_ms, bytes, device_name, retained, created_at
             FROM recordings WHERE id = ?1",
            [id],
            recording_from_row,
        )?)
    }

    pub fn get_recording(&self, id: &str) -> Result<Recording> {
        self.conn
            .query_row(
                "SELECT id, meeting_id, channel, path, format, sample_rate, channels, duration_ms, bytes, device_name, retained, created_at
                 FROM recordings WHERE id = ?1",
                [id],
                recording_from_row,
            )
            .optional()?
            .ok_or_else(|| StorageError::NotFound(format!("recording {id}")))
    }

    pub fn finalize_recording(&self, id: &str, duration_ms: i64, bytes: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE recordings SET duration_ms = ?2, bytes = ?3 WHERE id = ?1",
            params![id, duration_ms, bytes],
        )?;
        Ok(())
    }

    pub fn recordings_for(&self, meeting_id: &str) -> Result<Vec<Recording>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, meeting_id, channel, path, format, sample_rate, channels, duration_ms, bytes, device_name, retained, created_at
             FROM recordings WHERE meeting_id = ?1 ORDER BY created_at",
        )?;
        let rows = stmt.query_map([meeting_id], recording_from_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Retained recordings created before `cutoff` (RFC 3339), for retention cleanup.
    pub fn expired_recordings(&self, cutoff: &str) -> Result<Vec<Recording>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, meeting_id, channel, path, format, sample_rate, channels, duration_ms, bytes, device_name, retained, created_at
             FROM recordings WHERE retained = 1 AND created_at < ?1",
        )?;
        let rows = stmt.query_map([cutoff], recording_from_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Retained recordings whose file isn't sealed yet (made before
    /// encryption), oldest first.
    pub fn plain_recordings(&self) -> Result<Vec<Recording>> {
        let mut stmt = self.conn.prepare(
            "SELECT r.id, r.meeting_id, r.channel, r.path, r.format, r.sample_rate, r.channels, r.duration_ms, r.bytes, r.device_name, r.retained, r.created_at
             FROM recordings r JOIN meetings m ON m.id = r.meeting_id
             WHERE r.retained = 1 AND r.path NOT LIKE '%.enc' AND m.status NOT IN ('recording', 'paused')
             ORDER BY r.created_at",
        )?;
        let rows = stmt.query_map([], recording_from_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// (sealed, not sealed) counts of retained recordings.
    pub fn recording_encryption_counts(&self) -> Result<(i64, i64)> {
        Ok(self.conn.query_row(
            "SELECT coalesce(sum(path LIKE '%.enc'), 0), coalesce(sum(path NOT LIKE '%.enc'), 0) FROM recordings WHERE retained = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    }

    /// Points a recording at a new file (after sealing it). `false` if the
    /// recording no longer exists or moved meanwhile.
    pub fn move_recording(&self, id: &str, from: &str, to: &str, bytes: i64) -> Result<bool> {
        let n = self.conn.execute(
            "UPDATE recordings SET path = ?3, bytes = ?4 WHERE id = ?1 AND path = ?2 AND retained = 1",
            params![id, from, to, bytes],
        )?;
        Ok(n == 1)
    }

    /// Records that a recording's audio file was removed. Metadata is kept so
    /// the UI can explain that the audio is no longer available.
    pub fn mark_audio_deleted(&self, recording_id: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE recordings SET retained = 0, bytes = 0 WHERE id = ?1",
            [recording_id],
        )?;
        Ok(())
    }

    // ---- notes ------------------------------------------------------------

    pub fn get_notes(&self, meeting_id: &str) -> Result<Notes> {
        let found = self
            .conn
            .query_row(
                "SELECT meeting_id, body_md, updated_at FROM notes WHERE meeting_id = ?1",
                [meeting_id],
                |r| {
                    Ok(Notes {
                        meeting_id: r.get(0)?,
                        body_md: r.get(1)?,
                        updated_at: r.get(2)?,
                    })
                },
            )
            .optional()?;
        Ok(found.unwrap_or_else(|| Notes {
            meeting_id: meeting_id.to_string(),
            body_md: String::new(),
            updated_at: String::new(),
        }))
    }

    pub fn save_notes(&self, meeting_id: &str, body_md: &str) -> Result<Notes> {
        let ts = now();
        self.conn.execute(
            "INSERT INTO notes (meeting_id, body_md, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (meeting_id) DO UPDATE SET body_md = excluded.body_md, updated_at = excluded.updated_at",
            params![meeting_id, body_md, ts],
        )?;
        self.get_notes(meeting_id)
    }

    // ---- AI results (summaries, decisions, action items) -----------------------

    /// Saves one validated AI result atomically: the summary, the meeting's AI
    /// decisions (replaced), and AI action items, added straight to the to-do
    /// list. Existing to-dos are kept; new items that repeat one, or repeat
    /// one the user removed, are skipped. The meeting title is
    /// changed only when `new_title` is given (the caller checks it is still
    /// the automatic one). Earlier summaries stay as the meeting's summary
    /// history (newest is current).
    #[allow(clippy::too_many_arguments)]
    pub fn save_intelligence(
        &mut self,
        meeting_id: &str,
        payload: &serde_json::Value,
        provider: &str,
        model_id: &str,
        prompt_version: &str,
        decisions: &[AiDecision],
        actions: &[AiAction],
        new_title: Option<&str>,
    ) -> Result<IntelSaved> {
        let tx = self.conn.transaction()?;
        let ts = now();
        let summary_id = new_id();
        let schema_version = payload.get("schema_version").and_then(|v| v.as_str()).unwrap_or("1.0").to_string();
        tx.execute(
            "INSERT INTO summaries (id, meeting_id, schema_version, payload_json, provider, model_id, prompt_version, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![summary_id, meeting_id, schema_version, payload.to_string(), provider, model_id, prompt_version, ts],
        )?;
        replace_ai_decisions(&tx, meeting_id, decisions, &ts)?;
        let kept: Vec<String> = {
            let mut stmt = tx.prepare(
                "SELECT title FROM action_items WHERE meeting_id = ?1 UNION ALL SELECT title FROM removed_actions WHERE meeting_id = ?1",
            )?;
            let v = stmt.query_map([meeting_id], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
            v
        };
        let mut saved = IntelSaved { summary_id, ..Default::default() };
        let mut added: Vec<&str> = Vec::new();
        for a in actions {
            if kept.iter().any(|k| similar_titles(k, &a.title)) || added.iter().any(|k| similar_titles(k, &a.title)) {
                saved.skipped_duplicates += 1;
                continue;
            }
            tx.execute(
                "INSERT INTO action_items (id, meeting_id, title, owner, due_date, status, origin, confirmed, source_segment_ids, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'open', 'ai', 1, ?6, ?7, ?7)",
                params![new_id(), meeting_id, a.title, a.owner, a.due_date, serde_json::to_string(&a.source_segment_ids)?, ts],
            )?;
            added.push(&a.title);
            saved.added_actions += 1;
        }
        if let Some(t) = new_title.map(str::trim).filter(|t| !t.is_empty()) {
            tx.execute("UPDATE meetings SET title = ?2, updated_at = ?3 WHERE id = ?1", params![meeting_id, t, ts])?;
            saved.title_updated = true;
        }
        tx.commit()?;
        Ok(saved)
    }

    /// A meeting's summaries, newest (current) first.
    pub fn summary_versions(&self, meeting_id: &str) -> Result<Vec<SummaryVersion>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, created_at, provider, model_id, payload_json FROM summaries
             WHERE meeting_id = ?1 ORDER BY created_at DESC, rowid DESC",
        )?;
        let rows = stmt
            .query_map([meeting_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows
            .into_iter()
            .enumerate()
            .map(|(i, (id, created_at, provider, model_id, payload))| {
                let p: serde_json::Value = serde_json::from_str(&payload).unwrap_or_default();
                let s = |v: &serde_json::Value| v.as_str().map(str::to_string);
                SummaryVersion {
                    id,
                    created_at,
                    provider,
                    model_id,
                    template: s(&p["model_metadata"]["template"]),
                    edited: p["edited"].as_bool().unwrap_or(false),
                    restored_from: s(&p["restored_from"]),
                    current: i == 0,
                }
            })
            .collect())
    }

    /// One summary from a meeting's history.
    pub fn summary(&self, id: &str) -> Result<Option<Summary>> {
        self.summary_where("id = ?1", id)
    }

    /// Makes an older summary current again: a copy of it becomes the newest
    /// version (so the one it replaces stays in the history), and the
    /// meeting's AI decisions become that version's. To-dos are left alone.
    /// Returns the meeting.
    pub fn restore_summary(&mut self, id: &str) -> Result<String> {
        let old = self.summary(id)?.ok_or_else(|| StorageError::NotFound(format!("summary {id}")))?;
        let tx = self.conn.transaction()?;
        let ts = now();
        let mut payload = old.payload.clone();
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("restored_from".into(), serde_json::Value::String(old.created_at.clone()));
        }
        tx.execute(
            "INSERT INTO summaries (id, meeting_id, schema_version, payload_json, provider, model_id, prompt_version, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![new_id(), old.meeting_id, old.schema_version, payload.to_string(), old.provider, old.model_id, old.prompt_version, ts],
        )?;
        let decisions: Vec<AiDecision> = old.payload["decisions"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|d| {
                        Some(AiDecision {
                            description: d["description"].as_str()?.to_string(),
                            status: d["status"].as_str().unwrap_or("suggested").to_string(),
                            source_segment_ids: serde_json::from_value(d["source_segment_ids"].clone()).unwrap_or_default(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        replace_ai_decisions(&tx, &old.meeting_id, &decisions, &ts)?;
        tx.commit()?;
        Ok(old.meeting_id)
    }

    pub fn latest_summary(&self, meeting_id: &str) -> Result<Option<Summary>> {
        self.summary_where("meeting_id = ?1", meeting_id)
    }

    /// The newest summary matching `filter` (one `?1` parameter).
    fn summary_where(&self, filter: &str, value: &str) -> Result<Option<Summary>> {
        let row = self
            .conn
            .query_row(
                &format!(
                    "SELECT id, meeting_id, schema_version, payload_json, provider, model_id, prompt_version, created_at
                     FROM summaries WHERE {filter} ORDER BY created_at DESC, rowid DESC LIMIT 1"
                ),
                [value],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, String>(7)?,
                    ))
                },
            )
            .optional()?;
        Ok(match row {
            None => None,
            Some((id, meeting_id, schema_version, payload, provider, model_id, prompt_version, created_at)) => Some(Summary {
                id,
                meeting_id,
                schema_version,
                payload: serde_json::from_str(&payload)?,
                provider,
                model_id,
                prompt_version,
                created_at,
            }),
        })
    }

    pub fn decisions(&self, meeting_id: &str) -> Result<Vec<Decision>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, meeting_id, description, status, origin, source_segment_ids, created_at
             FROM decisions WHERE meeting_id = ?1 ORDER BY created_at, rowid",
        )?;
        let rows = stmt
            .query_map([meeting_id], |r| {
                Ok(Decision {
                    id: r.get(0)?,
                    meeting_id: r.get(1)?,
                    description: r.get(2)?,
                    status: r.get(3)?,
                    origin: r.get(4)?,
                    source_segment_ids: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(),
                    created_at: r.get(6)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// The user marks a decision as agreed ("confirmed") or only proposed.
    pub fn set_decision_status(&self, id: &str, status: &str) -> Result<()> {
        check_status(status, &["confirmed", "suggested"])?;
        let n = self.conn.execute("UPDATE decisions SET status = ?2 WHERE id = ?1", params![id, status])?;
        if n == 0 {
            return Err(StorageError::NotFound(format!("decision {id}")));
        }
        Ok(())
    }

    /// Saves the user's edits to a summary in place and marks it `edited`,
    /// so a new summary never replaces it without asking. The shape must
    /// stay that of a summary (an object with an overview).
    pub fn edit_summary(&self, id: &str, mut payload: serde_json::Value) -> Result<String> {
        let Some(obj) = payload.as_object_mut() else {
            return Err(StorageError::Invalid("a summary is an object".into()));
        };
        if !obj.get("summary").is_some_and(|s| s.is_string()) {
            return Err(StorageError::Invalid("a summary needs its overview".into()));
        }
        obj.insert("edited".into(), serde_json::Value::Bool(true));
        let meeting: Option<String> = self
            .conn
            .query_row("SELECT meeting_id FROM summaries WHERE id = ?1", [id], |r| r.get(0))
            .optional()?;
        let Some(meeting) = meeting else {
            return Err(StorageError::NotFound(format!("summary {id}")));
        };
        self.conn.execute("UPDATE summaries SET payload_json = ?2 WHERE id = ?1", params![id, serde_json::to_string(&payload)?])?;
        Ok(meeting)
    }

    /// Whether the meeting's current summary has the user's edits.
    pub fn summary_edited(&self, meeting_id: &str) -> Result<bool> {
        Ok(self
            .latest_summary(meeting_id)?
            .is_some_and(|s| s.payload.get("edited").and_then(|v| v.as_bool()).unwrap_or(false)))
    }

    pub fn delete_decision(&self, id: &str) -> Result<()> {
        self.conn.execute("DELETE FROM decisions WHERE id = ?1", [id])?;
        Ok(())
    }

    // ---- action items -----------------------------------------------------

    pub fn list_actions(&self, meeting_id: Option<&str>) -> Result<Vec<ActionItem>> {
        let base = format!(
            "SELECT {ACTION_COLUMNS} FROM action_items a LEFT JOIN meetings m ON m.id = a.meeting_id"
        );
        let order = " ORDER BY CASE a.status WHEN 'completed' THEN 1 WHEN 'cancelled' THEN 2 ELSE 0 END, \
                     a.due_date IS NULL, a.due_date, a.created_at DESC";
        let rows = match meeting_id {
            Some(id) => {
                let mut stmt = self.conn.prepare(&format!("{base} WHERE a.meeting_id = ?1{order}"))?;
                let v = stmt.query_map([id], action_from_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
                v
            }
            // Every to-do, from every meeting and the user's own.
            None => {
                let mut stmt = self.conn.prepare(&format!("{base} WHERE a.confirmed = 1{order}"))?;
                let v = stmt.query_map([], action_from_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
                v
            }
        };
        Ok(rows)
    }

    fn get_action(&self, id: &str) -> Result<ActionItem> {
        self.conn
            .query_row(
                &format!(
                    "SELECT {ACTION_COLUMNS} FROM action_items a LEFT JOIN meetings m ON m.id = a.meeting_id WHERE a.id = ?1"
                ),
                [id],
                action_from_row,
            )
            .optional()?
            .ok_or_else(|| StorageError::NotFound(format!("action {id}")))
    }

    /// Creates a user-authored (manual) action item.
    pub fn create_action(&self, new: &NewAction) -> Result<ActionItem> {
        let title = new.title.trim();
        if title.is_empty() {
            return Err(StorageError::Invalid("action title cannot be empty".into()));
        }
        let id = new_id();
        let ts = now();
        self.conn.execute(
            "INSERT INTO action_items (id, meeting_id, title, owner, due_date, status, origin, confirmed, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'open', 'user', 1, ?6, ?6)",
            params![id, new.meeting_id, title, blank_to_none(&new.owner), blank_to_none(&new.due_date), ts],
        )?;
        self.get_action(&id)
    }

    pub fn update_action(&self, id: &str, patch: &ActionPatch) -> Result<ActionItem> {
        let mut current = self.get_action(id)?;
        if let Some(t) = &patch.title {
            let t = t.trim();
            if t.is_empty() {
                return Err(StorageError::Invalid("action title cannot be empty".into()));
            }
            current.title = t.to_string();
        }
        if let Some(o) = &patch.owner {
            current.owner = blank_to_none(o);
        }
        if let Some(d) = &patch.due_date {
            current.due_date = blank_to_none(d);
        }
        if let Some(s) = &patch.status {
            check_status(s, &ACTION_STATUSES)?;
            current.status = s.clone();
        }
        if let Some(c) = patch.confirmed {
            current.confirmed = c;
        }
        self.conn.execute(
            "UPDATE action_items SET title = ?2, owner = ?3, due_date = ?4, status = ?5, confirmed = ?6, updated_at = ?7
             WHERE id = ?1",
            params![
                id,
                current.title,
                current.owner,
                current.due_date,
                current.status,
                current.confirmed,
                now()
            ],
        )?;
        self.get_action(id)
    }

    /// Removes a to-do. One Wisp AI added is remembered for its meeting, so
    /// making the summary again doesn't add it back.
    pub fn delete_action(&self, id: &str) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO removed_actions (meeting_id, title, removed_at)
             SELECT meeting_id, title, ?2 FROM action_items WHERE id = ?1 AND origin = 'ai' AND meeting_id IS NOT NULL",
            params![id, now()],
        )?;
        let n = tx.execute("DELETE FROM action_items WHERE id = ?1", [id])?;
        if n == 0 {
            return Err(StorageError::NotFound(format!("action {id}")));
        }
        tx.commit()?;
        Ok(())
    }

    // ---- transcript ---------------------------------------------------------

    /// Replaces a meeting's transcript and speakers atomically (a re-run never
    /// leaves a mix of old and new segments). User notes are untouched.
    /// Speakers get "Speaker N" labels in order of first appearance.
    pub fn replace_transcript(
        &self,
        meeting_id: &str,
        speakers: &[NewSpeaker],
        segments: &[NewSegment],
        model_revision: &str,
    ) -> Result<usize> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM transcript_segments WHERE meeting_id = ?1", [meeting_id])?;
        tx.execute("DELETE FROM speakers WHERE meeting_id = ?1", [meeting_id])?;
        // The old translation belonged to the old lines.
        tx.execute("UPDATE meetings SET translation_language = NULL WHERE id = ?1", [meeting_id])?;
        tx.execute("DELETE FROM intel_translations WHERE meeting_id = ?1", [meeting_id])?;
        let ts = now();

        // Number speakers by first appearance in time.
        let mut order: Vec<&str> = Vec::new();
        let mut by_time: Vec<&NewSegment> = segments.iter().collect();
        by_time.sort_by_key(|s| s.start_ms);
        for s in &by_time {
            if let Some(k) = s.speaker.as_deref() {
                if !order.contains(&k) && speakers.iter().any(|sp| sp.key == k) {
                    order.push(k);
                }
            }
        }
        let mut ids = std::collections::HashMap::new();
        for (pos, key) in order.iter().enumerate() {
            let sp = speakers.iter().find(|s| s.key == *key).expect("speaker exists");
            let id = new_id();
            tx.execute(
                "INSERT INTO speakers (id, meeting_id, label, channel, position, voice) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, meeting_id, format!("Speaker {}", pos + 1), sp.channel, pos as i64, sp.voice.as_deref().map(voices::to_blob)],
            )?;
            ids.insert(*key, id);
        }
        {
            let mut stmt = tx.prepare(
                "INSERT INTO transcript_segments
                   (id, meeting_id, speaker_id, channel, start_ms, end_ms, language, text, confidence, overlap, model_revision, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            )?;
            for s in segments {
                let speaker_id = s.speaker.as_deref().and_then(|k| ids.get(k));
                stmt.execute(params![
                    new_id(),
                    meeting_id,
                    speaker_id,
                    s.channel,
                    s.start_ms,
                    s.end_ms,
                    s.language,
                    s.text,
                    s.confidence,
                    s.overlap,
                    model_revision,
                    ts
                ])?;
            }
        }
        tx.commit()?;
        Ok(segments.len())
    }

    /// Appends provisional segments (live transcription during a recording).
    pub fn append_segments(&self, meeting_id: &str, segments: &[NewSegment], model_revision: &str) -> Result<()> {
        let ts = now();
        let mut stmt = self.conn.prepare(
            "INSERT INTO transcript_segments
               (id, meeting_id, channel, start_ms, end_ms, language, text, confidence, model_revision, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        )?;
        for s in segments {
            stmt.execute(params![
                new_id(),
                meeting_id,
                s.channel,
                s.start_ms,
                s.end_ms,
                s.language,
                s.text,
                s.confidence,
                model_revision,
                ts
            ])?;
        }
        Ok(())
    }

    pub fn transcript(&self, meeting_id: &str) -> Result<Vec<TranscriptSegment>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, meeting_id, speaker_id, channel, start_ms, end_ms, language, text, translated_text,
                    confidence, overlap, model_revision, edited
             FROM transcript_segments WHERE meeting_id = ?1 ORDER BY start_ms, rowid",
        )?;
        let rows = stmt
            .query_map([meeting_id], |r| {
                Ok(TranscriptSegment {
                    id: r.get(0)?,
                    meeting_id: r.get(1)?,
                    speaker_id: r.get(2)?,
                    channel: r.get(3)?,
                    start_ms: r.get(4)?,
                    end_ms: r.get(5)?,
                    language: r.get(6)?,
                    text: r.get(7)?,
                    translated_text: r.get(8)?,
                    confidence: r.get(9)?,
                    overlap: r.get(10)?,
                    model_revision: r.get(11)?,
                    edited: r.get(12)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// FR-06.08: the user corrects a line. Marked as edited.
    pub fn update_segment_text(&self, segment_id: &str, text: &str) -> Result<TranscriptSegment> {
        let text = text.trim();
        if text.is_empty() {
            return Err(StorageError::Invalid("a transcript line cannot be empty".into()));
        }
        let n = self.conn.execute(
            // A corrected line's translation no longer matches it.
            "UPDATE transcript_segments SET text = ?2, edited = 1, translated_text = NULL WHERE id = ?1",
            params![segment_id, text],
        )?;
        if n == 0 {
            return Err(StorageError::NotFound(format!("segment {segment_id}")));
        }
        self.segment(segment_id)
    }

    /// Language of the meeting's saved translation, if any.
    pub fn translation_language(&self, meeting_id: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT translation_language FROM meetings WHERE id = ?1", [meeting_id], |r| r.get(0))
            .optional()?
            .flatten())
    }

    /// Saves translated lines (ML-05). Switching language drops the previous
    /// translation first, so one meeting never mixes two languages. Lines
    /// that are not in this meeting are ignored.
    pub fn save_translations(&self, meeting_id: &str, language: &str, lines: &[(String, String)]) -> Result<usize> {
        let tx = self.conn.unchecked_transaction()?;
        let current: Option<String> =
            tx.query_row("SELECT translation_language FROM meetings WHERE id = ?1", [meeting_id], |r| r.get(0))?;
        if current.as_deref() != Some(language) {
            tx.execute("UPDATE transcript_segments SET translated_text = NULL WHERE meeting_id = ?1", [meeting_id])?;
            tx.execute("DELETE FROM intel_translations WHERE meeting_id = ?1", [meeting_id])?;
            tx.execute("UPDATE meetings SET translation_language = ?2 WHERE id = ?1", params![meeting_id, language])?;
        }
        let mut n = 0;
        {
            let mut stmt = tx.prepare("UPDATE transcript_segments SET translated_text = ?3 WHERE id = ?1 AND meeting_id = ?2")?;
            for (id, text) in lines {
                let t = text.trim();
                if !t.is_empty() {
                    n += stmt.execute(params![id, meeting_id, t])?;
                }
            }
        }
        tx.commit()?;
        Ok(n)
    }

    pub fn clear_translation(&self, meeting_id: &str) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("UPDATE transcript_segments SET translated_text = NULL WHERE meeting_id = ?1", [meeting_id])?;
        tx.execute("DELETE FROM intel_translations WHERE meeting_id = ?1", [meeting_id])?;
        tx.execute("UPDATE meetings SET translation_language = NULL WHERE id = ?1", [meeting_id])?;
        tx.commit()?;
        Ok(())
    }

    /// Keyword search across titles, transcripts (and their translations),
    /// notes, summaries, decisions and actions. Every word must appear; words
    /// of 3+ characters use the trigram index, shorter ones a scan.
    pub fn search(&self, q: &SearchQuery) -> Result<Vec<SearchHit>> {
        let terms = search_terms(&q.text);
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        let long: Vec<&String> = terms.iter().filter(|t| t.chars().count() >= 3).collect();
        let short: Vec<&String> = terms.iter().filter(|t| t.chars().count() < 3).collect();
        let mut sql = String::from(
            "SELECT f.kind, f.meeting_id, m.title, m.started_at, f.ref_id, f.start_ms, f.text
             FROM search_fts f JOIN meetings m ON m.id = f.meeting_id WHERE 1 = 1",
        );
        let mut args: Vec<rusqlite::types::Value> = Vec::new();
        if !long.is_empty() {
            let expr = long.iter().map(|t| format!("\"{}\"", t.replace('"', "\"\""))).collect::<Vec<_>>().join(" AND ");
            sql.push_str(" AND search_fts MATCH ?");
            args.push(expr.into());
        }
        for t in &short {
            sql.push_str(" AND f.text LIKE ? ESCAPE '\\'");
            let esc = t.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
            args.push(format!("%{esc}%").into());
        }
        // Only the newest summary of each meeting.
        sql.push_str(
            " AND (f.kind <> 'summary' OR f.ref_id = (SELECT s.id FROM summaries s WHERE s.meeting_id = f.meeting_id
                                                       ORDER BY s.created_at DESC, s.rowid DESC LIMIT 1))",
        );
        if !q.include_archived {
            sql.push_str(" AND m.archived = 0");
        }
        if let Some(id) = &q.meeting_id {
            sql.push_str(" AND f.meeting_id = ?");
            args.push(id.clone().into());
        }
        if let Some(from) = &q.from {
            sql.push_str(" AND m.started_at >= ?");
            args.push(from.clone().into());
        }
        if let Some(to) = &q.to {
            sql.push_str(" AND m.started_at <= ?");
            args.push(to.clone().into());
        }
        sql.push_str(if long.is_empty() { " ORDER BY m.started_at DESC" } else { " ORDER BY bm25(search_fts), m.started_at DESC" });
        sql.push_str(" LIMIT ?");
        args.push((q.limit.unwrap_or(100).clamp(1, 500) as i64).into());
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(args), |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, Option<i64>>(5)?,
                    r.get::<_, String>(6)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows
            .into_iter()
            .map(|(kind, meeting_id, meeting_title, started_at, ref_id, start_ms, text)| {
                let (snippet, highlights) = snippet(&text, &terms);
                SearchHit { kind, meeting_id, meeting_title, started_at, ref_id, start_ms, snippet, highlights, matched: words() }
            })
            .collect())
    }

    /// The texts of the latest summary, the decisions and the action items
    /// that a translation covers, as `(key, text)`. Keys: `summary`,
    /// `topic.<i>.title`, `topic.<i>.description`, `blocker.<i>`,
    /// `question.<i>`, `followup.<i>`, `decision.<id>`, `action.<id>`.
    pub fn intel_sources(&self, meeting_id: &str) -> Result<Vec<(String, String)>> {
        let mut out: Vec<(String, String)> = Vec::new();
        let mut push = |k: String, t: &str| {
            if !t.trim().is_empty() {
                out.push((k, t.to_string()));
            }
        };
        if let Some(s) = self.latest_summary(meeting_id)? {
            let p = &s.payload;
            let text = |v: &serde_json::Value, f: &str| v.get(f).and_then(|x| x.as_str()).unwrap_or("").to_string();
            push("summary".into(), &text(p, "summary"));
            let list = |f: &str| p.get(f).and_then(|x| x.as_array()).cloned().unwrap_or_default();
            for (i, t) in list("topics").iter().enumerate() {
                push(format!("topic.{i}.title"), &text(t, "title"));
                push(format!("topic.{i}.description"), &text(t, "description"));
            }
            for (field, key) in [("blockers", "blocker"), ("open_questions", "question"), ("follow_ups", "followup")] {
                for (i, n) in list(field).iter().enumerate() {
                    push(format!("{key}.{i}"), &text(n, "description"));
                }
            }
        }
        for d in self.decisions(meeting_id)? {
            push(format!("decision.{}", d.id), &d.description);
        }
        let mut stmt = self.conn.prepare("SELECT id, title FROM action_items WHERE meeting_id = ?1 ORDER BY created_at, rowid")?;
        let actions = stmt
            .query_map([meeting_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (id, title) in actions {
            push(format!("action.{id}"), &title);
        }
        Ok(out)
    }

    /// Saves translated summary/decision/action texts for the meeting's
    /// translation language. `items` are `(key, source text, translation)`;
    /// a source that no longer matches the meeting is ignored.
    pub fn save_intel_translations(&self, meeting_id: &str, language: &str, items: &[(String, String, String)]) -> Result<usize> {
        let current = self.translation_language(meeting_id)?;
        if current.as_deref() != Some(language) {
            // The transcript decides the language; translate it first.
            return Err(StorageError::Invalid(format!("this meeting is not being translated into {language}")));
        }
        let sources: std::collections::HashMap<String, String> = self.intel_sources(meeting_id)?.into_iter().collect();
        let tx = self.conn.unchecked_transaction()?;
        let mut n = 0;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO intel_translations (meeting_id, key, source_text, text) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (meeting_id, key) DO UPDATE SET source_text = excluded.source_text, text = excluded.text",
            )?;
            for (key, source, text) in items {
                let t = text.trim();
                if t.is_empty() || sources.get(key) != Some(source) {
                    continue;
                }
                n += stmt.execute(params![meeting_id, key, source, t])?;
            }
        }
        tx.commit()?;
        Ok(n)
    }

    /// Translations that still match their source text, by key.
    pub fn intel_translations(&self, meeting_id: &str) -> Result<std::collections::HashMap<String, String>> {
        let sources: std::collections::HashMap<String, String> = self.intel_sources(meeting_id)?.into_iter().collect();
        let mut stmt = self.conn.prepare("SELECT key, source_text, text FROM intel_translations WHERE meeting_id = ?1")?;
        let rows = stmt
            .query_map([meeting_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows.into_iter().filter(|(k, src, _)| sources.get(k) == Some(src)).map(|(k, _, t)| (k, t)).collect())
    }

    fn segment(&self, segment_id: &str) -> Result<TranscriptSegment> {
        let meeting_id: String =
            self.conn.query_row("SELECT meeting_id FROM transcript_segments WHERE id = ?1", [segment_id], |r| r.get(0))?;
        self.transcript(&meeting_id)?
            .into_iter()
            .find(|s| s.id == segment_id)
            .ok_or_else(|| StorageError::NotFound(format!("segment {segment_id}")))
    }

    /// Re-attributes one line to another speaker of the same meeting (or none).
    pub fn set_segment_speaker(&self, segment_id: &str, speaker_id: Option<&str>) -> Result<()> {
        if let Some(sp) = speaker_id {
            let same_meeting: bool = self.conn.query_row(
                "SELECT EXISTS (SELECT 1 FROM speakers s JOIN transcript_segments t ON t.meeting_id = s.meeting_id
                                WHERE s.id = ?1 AND t.id = ?2)",
                params![sp, segment_id],
                |r| r.get(0),
            )?;
            if !same_meeting {
                return Err(StorageError::Invalid("speaker belongs to another meeting".into()));
            }
        }
        self.conn.execute(
            "UPDATE transcript_segments SET speaker_id = ?2, overlap = 0, edited = 1 WHERE id = ?1",
            params![segment_id, speaker_id],
        )?;
        Ok(())
    }

    pub fn speakers(&self, meeting_id: &str) -> Result<Vec<Speaker>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, meeting_id, label, display_name, channel, position, recognized, voice IS NOT NULL, name_source FROM speakers
             WHERE meeting_id = ?1 ORDER BY position, rowid",
        )?;
        let rows = stmt
            .query_map([meeting_id], |r| {
                Ok(Speaker {
                    id: r.get(0)?,
                    meeting_id: r.get(1)?,
                    label: r.get(2)?,
                    display_name: r.get(3)?,
                    channel: r.get(4)?,
                    position: r.get(5)?,
                    recognized: r.get(6)?,
                    has_voice: r.get(7)?,
                    name_source: r.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// FR-06.11: name a speaker (empty clears the name back to "Speaker N").
    pub fn rename_speaker(&self, speaker_id: &str, name: &str) -> Result<()> {
        let name = name.trim();
        let value = if name.is_empty() { None } else { Some(name) };
        // A name the user typed (or confirmed) is theirs, not a recognition.
        let n = self.conn.execute("UPDATE speakers SET display_name = ?2, recognized = 0, name_source = NULL WHERE id = ?1", params![speaker_id, value])?;
        if n == 0 {
            return Err(StorageError::NotFound(format!("speaker {speaker_id}")));
        }
        Ok(())
    }

    /// Merges `from` into `into` (diarization split one person in two).
    pub fn merge_speakers(&self, from: &str, into: &str) -> Result<()> {
        if from == into {
            return Ok(());
        }
        let same: bool = self.conn.query_row(
            "SELECT (SELECT meeting_id FROM speakers WHERE id = ?1) = (SELECT meeting_id FROM speakers WHERE id = ?2)",
            params![from, into],
            |r| r.get::<_, Option<bool>>(0).map(|v| v.unwrap_or(false)),
        )?;
        if !same {
            return Err(StorageError::Invalid("speakers belong to different meetings".into()));
        }
        let tx = self.conn.unchecked_transaction()?;
        // Counts as the user's change, so a re-run asks before undoing it.
        tx.execute("UPDATE transcript_segments SET speaker_id = ?2, edited = 1 WHERE speaker_id = ?1", params![from, into])?;
        tx.execute("UPDATE speakers SET voice = COALESCE(voice, (SELECT voice FROM speakers WHERE id = ?1)) WHERE id = ?2", params![from, into])?;
        tx.execute("DELETE FROM speakers WHERE id = ?1", [from])?;
        tx.commit()?;
        Ok(())
    }

    /// True when the user has corrected lines or named speakers.
    pub fn transcript_has_user_changes(&self, meeting_id: &str) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM transcript_segments WHERE meeting_id = ?1 AND edited = 1)
                 OR EXISTS (SELECT 1 FROM speakers WHERE meeting_id = ?1 AND display_name IS NOT NULL AND recognized = 0)",
            [meeting_id],
            |r| r.get(0),
        )?)
    }

    // ---- processing jobs --------------------------------------------------

    fn job_from_row(r: &Row<'_>) -> rusqlite::Result<Job> {
        Ok(Job {
            id: r.get(0)?,
            meeting_id: r.get(1)?,
            kind: r.get(2)?,
            status: r.get(3)?,
            attempts: r.get(4)?,
            error: r.get(5)?,
            created_at: r.get(6)?,
            updated_at: r.get(7)?,
            replace_edits: r.get(8)?,
            options: r.get(9)?,
        })
    }

    /// Queues a job, reusing an existing queued/running one for the same
    /// meeting and kind (no duplicate work).
    /// `replace_edits` records that the user confirmed replacing their corrections.
    pub fn enqueue_job(&self, meeting_id: &str, kind: &str, replace_edits: bool) -> Result<Job> {
        self.enqueue_job_with(meeting_id, kind, replace_edits, None)
    }

    /// Like [`Self::enqueue_job`], with kind-specific options (JSON). A queued
    /// job of the same kind takes the newest options.
    pub fn enqueue_job_with(&self, meeting_id: &str, kind: &str, replace_edits: bool, options: Option<&str>) -> Result<Job> {
        if let Some(j) = self.latest_job(meeting_id, kind)? {
            if j.status == "queued" {
                if let Some(o) = options {
                    self.conn.execute("UPDATE processing_jobs SET options = ?2 WHERE id = ?1", params![j.id, o])?;
                }
            }
            if j.status == "queued" || j.status == "running" {
                if replace_edits && !j.replace_edits {
                    self.conn.execute("UPDATE processing_jobs SET replace_edits = 1 WHERE id = ?1", [&j.id])?;
                }
                return self.get_job(&j.id);
            }
        }
        let id = new_id();
        let ts = now();
        self.conn.execute(
            "INSERT INTO processing_jobs (id, meeting_id, kind, status, created_at, updated_at, replace_edits, options)
             VALUES (?1, ?2, ?3, 'queued', ?4, ?4, ?5, ?6)",
            params![id, meeting_id, kind, ts, replace_edits, options.unwrap_or("{}")],
        )?;
        self.get_job(&id)
    }

    pub fn get_job(&self, id: &str) -> Result<Job> {
        self.conn
            .query_row(
                "SELECT id, meeting_id, kind, status, attempts, error, created_at, updated_at, replace_edits, options FROM processing_jobs WHERE id = ?1",
                [id],
                Self::job_from_row,
            )
            .optional()?
            .ok_or_else(|| StorageError::NotFound(format!("job {id}")))
    }

    pub fn latest_job(&self, meeting_id: &str, kind: &str) -> Result<Option<Job>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, meeting_id, kind, status, attempts, error, created_at, updated_at, replace_edits, options FROM processing_jobs
                 WHERE meeting_id = ?1 AND kind = ?2 ORDER BY created_at DESC, rowid DESC LIMIT 1",
                params![meeting_id, kind],
                Self::job_from_row,
            )
            .optional()?)
    }

    /// Oldest queued job of a kind that `accept` allows; marks it running and
    /// counts the attempt.
    pub fn claim_next_job_where(&self, kind: &str, accept: impl Fn(&Job) -> bool) -> Result<Option<Job>> {
        let queued: Vec<Job> = {
            let mut stmt = self.conn.prepare(
                "SELECT id, meeting_id, kind, status, attempts, error, created_at, updated_at, replace_edits, options
                 FROM processing_jobs WHERE kind = ?1 AND status = 'queued' ORDER BY created_at, rowid",
            )?;
            let v = stmt.query_map([kind], Self::job_from_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
            v
        };
        let Some(job) = queued.into_iter().find(|j| accept(j)) else { return Ok(None) };
        self.conn.execute(
            "UPDATE processing_jobs SET status = 'running', attempts = attempts + 1, error = NULL, updated_at = ?2 WHERE id = ?1",
            params![job.id, now()],
        )?;
        Ok(Some(self.get_job(&job.id)?))
    }

    /// Oldest queued job of a kind; marks it running and counts the attempt.
    pub fn claim_next_job(&self, kind: &str) -> Result<Option<Job>> {
        let next: Option<String> = self
            .conn
            .query_row(
                "SELECT id FROM processing_jobs WHERE kind = ?1 AND status = 'queued' ORDER BY created_at, rowid LIMIT 1",
                [kind],
                |r| r.get(0),
            )
            .optional()?;
        let Some(id) = next else { return Ok(None) };
        self.conn.execute(
            "UPDATE processing_jobs SET status = 'running', attempts = attempts + 1, error = NULL, updated_at = ?2 WHERE id = ?1",
            params![id, now()],
        )?;
        Ok(Some(self.get_job(&id)?))
    }

    pub fn set_job_status(&self, id: &str, status: &str, error: Option<&str>) -> Result<()> {
        check_status(status, &JOB_STATUSES)?;
        self.conn.execute(
            "UPDATE processing_jobs SET status = ?2, error = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, status, error, now()],
        )?;
        Ok(())
    }

    /// After a crash, jobs left running go back to the queue.
    pub fn requeue_running_jobs(&self) -> Result<usize> {
        Ok(self.conn.execute(
            "UPDATE processing_jobs SET status = 'queued', updated_at = ?1 WHERE status = 'running'",
            [now()],
        )?)
    }

    // ---- settings ---------------------------------------------------------

    pub fn get_setting(&self, key: &str) -> Result<Option<serde_json::Value>> {
        let raw: Option<String> = self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))
            .optional()?;
        Ok(raw.and_then(|s| serde_json::from_str(&s).ok()))
    }

    pub fn set_setting(&self, key: &str, value: &serde_json::Value) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value.to_string()],
        )?;
        Ok(())
    }

    /// Removes every setting whose key starts with `prefix`; returns how many.
    pub fn delete_settings_with_prefix(&self, prefix: &str) -> Result<usize> {
        Ok(self.conn.execute("DELETE FROM settings WHERE substr(key, 1, length(?1)) = ?1", [prefix])?)
    }

    pub fn all_settings(&self) -> Result<serde_json::Map<String, serde_json::Value>> {
        let mut stmt = self.conn.prepare("SELECT key, value FROM settings")?;
        let mut out = serde_json::Map::new();
        for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (k, v) = row?;
            if let Ok(v) = serde_json::from_str(&v) {
                out.insert(k, v);
            }
        }
        Ok(out)
    }

    // ---- privacy audit ----------------------------------------------------

    pub fn log_privacy_event(&self, kind: &str, meeting_id: Option<&str>, detail: Option<&str>) -> Result<()> {
        self.conn.execute(
            "INSERT INTO privacy_events (at, kind, meeting_id, detail) VALUES (?1, ?2, ?3, ?4)",
            params![now(), kind, meeting_id, detail],
        )?;
        Ok(())
    }
}

fn blank_to_none(v: &Option<String>) -> Option<String> {
    v.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(String::from)
}

#[cfg(test)]
mod tests;

/// Words of a search, lower-cased; quotes keep a phrase together.
pub(crate) fn search_terms(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (i, part) in text.split('"').enumerate() {
        if i % 2 == 1 {
            let p = part.trim().to_lowercase();
            if !p.is_empty() {
                out.push(p);
            }
        } else {
            out.extend(part.split_whitespace().map(|w| w.trim_matches(|c: char| c.is_ascii_punctuation()).to_lowercase()).filter(|w| !w.is_empty()));
        }
    }
    out.truncate(12);
    out
}

/// A window of about 160 characters around the first match, and where each
/// term matches inside it (UTF-16 offsets, as JavaScript counts).
pub(crate) fn snippet(text: &str, terms: &[String]) -> (String, Vec<[usize; 2]>) {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = text.chars().collect();
    let lower: Vec<char> = chars.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
    let find = |needle: &[char], from: usize| -> Option<usize> {
        if needle.is_empty() || needle.len() > lower.len() {
            return None;
        }
        (from..=lower.len() - needle.len()).find(|&i| lower[i..i + needle.len()] == *needle)
    };
    let needles: Vec<Vec<char>> = terms.iter().map(|t| t.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect()).collect();
    let first = needles.iter().filter_map(|n| find(n, 0)).min().unwrap_or(0);
    let start = first.saturating_sub(60);
    let end = (start + 160).min(chars.len());
    let mut s: String = chars[start..end].iter().collect();
    let prefix = if start > 0 { "…" } else { "" };
    if end < chars.len() {
        s.push('…');
    }
    let utf16 = |a: usize, b: usize| -> usize { chars[a..b].iter().map(|c| c.len_utf16()).sum() };
    let base = prefix.encode_utf16().count();
    let mut hl = Vec::new();
    // One-letter words still have to match, but marking each "a" is noise.
    for n in needles.iter().filter(|n| n.len() > 1) {
        let mut at = start;
        while let Some(i) = find(n, at) {
            if i + n.len() > end {
                break;
            }
            let a = base + utf16(start, i);
            hl.push([a, a + utf16(i, i + n.len())]);
            at = i + n.len();
        }
    }
    hl.sort();
    (format!("{prefix}{s}"), hl)
}
