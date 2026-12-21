//! Persistent memory (FR-17): lasting facts about people, projects, topics
//! and terms. Wisp AI suggests them from meetings and the user approves,
//! edits, disables or deletes each one; preferences are written by the user.
//! Each AI entry keeps its source meetings, and deleting a source meeting
//! invalidates it (see `migration_009.sql`).

use rusqlite::{params, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

use crate::{new_id, now, Db, Result, StorageError};

pub const MEMORY_KINDS: &[&str] = &["person", "organization", "project", "topic", "term", "preference"];
const STATUSES: &[&str] = &["suggested", "active", "disabled", "dismissed"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MemorySource {
    pub meeting_id: String,
    pub meeting_title: String,
    pub started_at: String,
    pub segment_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MemoryEntry {
    pub id: String,
    /// person, project, topic, term or preference.
    pub kind: String,
    /// Who or what it is about, e.g. "Priya" or "PAY-482".
    pub subject: String,
    pub detail: String,
    /// suggested (waiting for the user), active, disabled or dismissed.
    pub status: String,
    /// "ai" (suggested from meetings) or "user".
    pub origin: String,
    /// A source meeting was deleted: the user should check it.
    pub invalidated: bool,
    pub sources: Vec<MemorySource>,
    pub created_at: String,
    pub updated_at: String,
}

/// A fact Wisp AI found in one meeting, with its evidence lines.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MemorySuggestion {
    pub kind: String,
    pub subject: String,
    pub detail: String,
    pub segment_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewMemory {
    pub kind: String,
    pub subject: String,
    pub detail: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MemoryPatch {
    pub kind: Option<String>,
    pub subject: Option<String>,
    pub detail: Option<String>,
    pub status: Option<String>,
}

fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn clean(field: &str, value: &str, max: usize) -> Result<String> {
    let v = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if v.is_empty() {
        return Err(StorageError::Invalid(format!("{field} cannot be empty")));
    }
    if v.chars().count() > max {
        return Err(StorageError::Invalid(format!("{field} is longer than {max} characters")));
    }
    Ok(v)
}

fn check_kind(kind: &str) -> Result<()> {
    if MEMORY_KINDS.contains(&kind) {
        Ok(())
    } else {
        Err(StorageError::Invalid(format!("memory kind '{kind}'")))
    }
}

const COLUMNS: &str = "e.id, e.kind, e.subject, e.detail, e.status, e.origin, e.invalidated, e.created_at, e.updated_at";

fn entry_from_row(r: &Row<'_>) -> rusqlite::Result<MemoryEntry> {
    Ok(MemoryEntry {
        id: r.get(0)?,
        kind: r.get(1)?,
        subject: r.get(2)?,
        detail: r.get(3)?,
        status: r.get(4)?,
        origin: r.get(5)?,
        invalidated: r.get(6)?,
        sources: Vec::new(),
        created_at: r.get(7)?,
        updated_at: r.get(8)?,
    })
}

impl Db {
    fn with_sources(&self, mut entries: Vec<MemoryEntry>) -> Result<Vec<MemoryEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT s.meeting_id, m.title, COALESCE(m.started_at, m.created_at), s.segment_ids
             FROM memory_sources s JOIN meetings m ON m.id = s.meeting_id
             WHERE s.memory_id = ?1 ORDER BY COALESCE(m.started_at, m.created_at) DESC",
        )?;
        for e in &mut entries {
            e.sources = stmt
                .query_map([&e.id], |r| {
                    Ok(MemorySource {
                        meeting_id: r.get(0)?,
                        meeting_title: r.get(1)?,
                        started_at: r.get(2)?,
                        segment_ids: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default(),
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
        }
        Ok(entries)
    }

    /// Every memory entry the user can see (not dismissed): suggestions
    /// first, then by kind and subject.
    pub fn list_memory(&self) -> Result<Vec<MemoryEntry>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {COLUMNS} FROM memory_entries e WHERE e.status != 'dismissed'
             ORDER BY e.status != 'suggested', e.kind, e.subject COLLATE NOCASE, e.created_at"
        ))?;
        let rows = stmt.query_map([], entry_from_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        self.with_sources(rows)
    }

    pub fn get_memory(&self, id: &str) -> Result<MemoryEntry> {
        let e = self
            .conn
            .query_row(&format!("SELECT {COLUMNS} FROM memory_entries e WHERE e.id = ?1"), [id], entry_from_row)
            .optional()?
            .ok_or_else(|| StorageError::NotFound(format!("memory {id}")))?;
        Ok(self.with_sources(vec![e])?.remove(0))
    }

    /// Active entries about `subject` (in the subject or the detail), for
    /// preparation briefs. Disabled entries are never used.
    pub fn memory_about(&self, subject: &str) -> Result<Vec<MemoryEntry>> {
        let words: Vec<String> = subject
            .split(|c: char| !c.is_alphanumeric() && c != '-')
            .filter(|w| w.chars().count() >= 3)
            .map(|w| format!("%{}%", w.to_lowercase().replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")))
            .take(8)
            .collect();
        if words.is_empty() {
            return Ok(Vec::new());
        }
        let cond = (0..words.len())
            .map(|i| format!("(lower(e.subject) LIKE ?{0} ESCAPE '\\' OR lower(e.detail) LIKE ?{0} ESCAPE '\\')", i + 1))
            .collect::<Vec<_>>()
            .join(" OR ");
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {COLUMNS} FROM memory_entries e WHERE e.status = 'active' AND ({cond})
             ORDER BY e.kind = 'preference' DESC, e.kind, e.subject COLLATE NOCASE LIMIT 20"
        ))?;
        let rows = stmt.query_map(rusqlite::params_from_iter(words.iter()), entry_from_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        self.with_sources(rows)
    }

    /// The user writes an entry (a preference, or a fact they want kept).
    pub fn create_memory(&self, new: &NewMemory) -> Result<MemoryEntry> {
        check_kind(&new.kind)?;
        let subject = clean("subject", &new.subject, 120)?;
        let detail = clean("detail", &new.detail, 600)?;
        let id = new_id();
        let ts = now();
        self.conn.execute(
            "INSERT INTO memory_entries (id, kind, subject, detail, status, origin, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 'active', 'user', ?5, ?5)",
            params![id, new.kind, subject, detail, ts],
        )?;
        self.get_memory(&id)
    }

    /// Approve (`status: active`), edit, disable or dismiss an entry. Any
    /// change by the user clears the "source deleted" flag: they have looked.
    pub fn update_memory(&self, id: &str, patch: &MemoryPatch) -> Result<MemoryEntry> {
        let cur = self.get_memory(id)?;
        let kind = patch.kind.clone().unwrap_or(cur.kind);
        check_kind(&kind)?;
        let subject = match &patch.subject {
            Some(s) => clean("subject", s, 120)?,
            None => cur.subject,
        };
        let detail = match &patch.detail {
            Some(s) => clean("detail", s, 600)?,
            None => cur.detail,
        };
        let status = patch.status.clone().unwrap_or(cur.status);
        if !STATUSES.contains(&status.as_str()) {
            return Err(StorageError::Invalid(format!("memory status '{status}'")));
        }
        self.conn.execute(
            "UPDATE memory_entries SET kind = ?2, subject = ?3, detail = ?4, status = ?5, invalidated = 0, updated_at = ?6 WHERE id = ?1",
            params![id, kind, subject, detail, status, now()],
        )?;
        self.get_memory(id)
    }

    pub fn delete_memory(&self, id: &str) -> Result<()> {
        self.conn.execute("DELETE FROM memory_entries WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Deletes every memory entry. Returns how many.
    pub fn clear_memory(&self) -> Result<usize> {
        Ok(self.conn.execute("DELETE FROM memory_entries", [])?)
    }

    /// Saves Wisp AI's suggestions from one meeting. Suggestions from an
    /// earlier run on this meeting that the user has not acted on are
    /// replaced. A fact already known (same kind, subject and detail, in any
    /// status, including dismissed) only gains this meeting as a source, so
    /// a dismissed fact is not suggested again. Returns how many new
    /// suggestions wait for the user.
    pub fn save_memory_suggestions(&mut self, meeting_id: &str, items: &[MemorySuggestion]) -> Result<usize> {
        let tx = self.conn.transaction()?;
        // Old untouched suggestions that came only from this meeting.
        tx.execute(
            "DELETE FROM memory_entries WHERE origin = 'ai' AND status = 'suggested'
               AND id IN (SELECT memory_id FROM memory_sources WHERE meeting_id = ?1)
               AND NOT EXISTS (SELECT 1 FROM memory_sources s WHERE s.memory_id = memory_entries.id AND s.meeting_id != ?1)",
            [meeting_id],
        )?;
        let existing: Vec<(String, String, String, String)> = {
            let mut stmt = tx.prepare("SELECT id, kind, subject, detail FROM memory_entries")?;
            let v = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            v
        };
        let mut known: Vec<(String, String, String, String)> =
            existing.into_iter().map(|(id, k, s, d)| (id, k, norm(&s), norm(&d))).collect();
        let ts = now();
        let mut added = 0;
        for it in items {
            if check_kind(&it.kind).is_err() || it.kind == "preference" {
                continue;
            }
            let (Ok(subject), Ok(detail)) = (clean("subject", &it.subject, 120), clean("detail", &it.detail, 600)) else {
                continue;
            };
            let ids = serde_json::to_string(&it.segment_ids)?;
            let (ns, nd) = (norm(&subject), norm(&detail));
            let id = match known.iter().find(|(_, k, s, d)| *k == it.kind && *s == ns && *d == nd) {
                Some((id, ..)) => id.clone(),
                None => {
                    let id = new_id();
                    tx.execute(
                        "INSERT INTO memory_entries (id, kind, subject, detail, status, origin, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, 'suggested', 'ai', ?5, ?5)",
                        params![id, it.kind, subject, detail, ts],
                    )?;
                    known.push((id.clone(), it.kind.clone(), ns, nd));
                    added += 1;
                    id
                }
            };
            tx.execute(
                "INSERT INTO memory_sources (memory_id, meeting_id, segment_ids) VALUES (?1, ?2, ?3)
                 ON CONFLICT (memory_id, meeting_id) DO UPDATE SET segment_ids = excluded.segment_ids",
                params![id, meeting_id, ids],
            )?;
        }
        tx.commit()?;
        Ok(added)
    }

    /// How many suggestions wait for the user.
    pub fn memory_suggestion_count(&self) -> Result<i64> {
        Ok(self.conn.query_row("SELECT COUNT(*) FROM memory_entries WHERE status = 'suggested'", [], |r| r.get(0))?)
    }

    /// Decisions across meetings, newest meeting first, with the meeting
    /// title and date (the memory page's "decisions" and briefs).
    pub fn recent_decisions(&self, meeting_ids: Option<&[String]>, limit: usize) -> Result<Vec<(crate::Decision, String, String)>> {
        let mut sql = String::from(
            "SELECT d.id, d.meeting_id, d.description, d.status, d.origin, d.source_segment_ids, d.created_at,
                    m.title, COALESCE(m.started_at, m.created_at)
             FROM decisions d JOIN meetings m ON m.id = d.meeting_id WHERE m.archived = 0",
        );
        let ids = meeting_ids.unwrap_or(&[]);
        if meeting_ids.is_some() {
            if ids.is_empty() {
                return Ok(Vec::new());
            }
            sql.push_str(&format!(" AND d.meeting_id IN ({})", (1..=ids.len()).map(|i| format!("?{i}")).collect::<Vec<_>>().join(",")));
        }
        sql.push_str(&format!(" ORDER BY COALESCE(m.started_at, m.created_at) DESC, d.created_at LIMIT {}", limit.clamp(1, 500)));
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(ids.iter()), |r| {
                Ok((
                    crate::Decision {
                        id: r.get(0)?,
                        meeting_id: r.get(1)?,
                        description: r.get(2)?,
                        status: r.get(3)?,
                        origin: r.get(4)?,
                        source_segment_ids: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(),
                        created_at: r.get(6)?,
                    },
                    r.get(7)?,
                    r.get(8)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Meetings where `name` is a named speaker or owns an action item.
    pub fn meetings_with_person(&self, name: &str) -> Result<Vec<String>> {
        let name = name.trim();
        if name.chars().count() < 2 {
            return Ok(Vec::new());
        }
        let mut stmt = self.conn.prepare(
            "SELECT meeting_id FROM speakers WHERE display_name IS NOT NULL AND lower(display_name) = lower(?1)
             UNION SELECT meeting_id FROM action_items WHERE meeting_id IS NOT NULL AND lower(owner) = lower(?1)",
        )?;
        let rows = stmt.query_map([name], |r| r.get(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Names people were given (speaker names and action owners), most
    /// frequent first: suggestions for preparation.
    pub fn known_people(&self, limit: usize) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT name FROM (
               SELECT trim(display_name) AS name FROM speakers WHERE display_name IS NOT NULL AND trim(display_name) != ''
               UNION ALL SELECT trim(owner) FROM action_items WHERE owner IS NOT NULL AND trim(owner) != '' AND confirmed = 1
               UNION ALL SELECT subject FROM memory_entries WHERE kind = 'person' AND status = 'active')
             GROUP BY lower(name) ORDER BY COUNT(*) DESC, name LIMIT {}",
            limit.clamp(1, 100)
        ))?;
        let rows = stmt.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}
