//! Search by meaning (FR-15.02/03): the passages of a meeting, their vectors
//! (sqlite-vec, in the same database file) and nearest-neighbour search.
//! Embeddings come from the app (the local search model); this module only
//! stores and compares them.

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::{now, search_terms, snippet, Db, Result, SearchHit, SearchQuery, StorageError};

/// Vector size kept per passage (the model's first 512 dimensions,
/// re-normalised; Qwen3-Embedding is trained for this).
pub const SEARCH_DIMS: usize = 512;

/// A transcript window holds lines until it has about this many characters…
const WINDOW_CHARS: usize = 700;
/// …or spans this long.
const WINDOW_MS: i64 = 75_000;

/// Registers sqlite-vec for every connection this process opens.
pub(crate) fn register_vec() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        #[allow(clippy::missing_transmute_annotations)]
        rusqlite::ffi::sqlite3_auto_extension(Some(std::mem::transmute(sqlite_vec::sqlite3_vec_init as *const ())));
    });
}

/// A piece of a meeting that search can find and Ask AI can cite.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Passage {
    /// line (a window of transcript lines), summary, decision, action or notes.
    pub kind: String,
    /// First line id of a window; decision/action id; summary id; meeting id for notes.
    pub ref_id: String,
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PassageHit {
    pub id: i64,
    pub meeting_id: String,
    pub meeting_title: String,
    pub started_at: String,
    #[serde(flatten)]
    pub passage: Passage,
    /// Cosine distance, 0 (same meaning) to 2.
    pub distance: f32,
}

fn blob(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// FNV-1a: stable across Rust versions, unlike `DefaultHasher`.
fn fnv(parts: &[Passage]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for p in parts {
        for b in p.kind.bytes().chain([0]).chain(p.ref_id.bytes()).chain([0]).chain(p.text.bytes()).chain([1]) {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}

impl Db {
    /// What search indexes for a meeting: transcript windows (with speaker
    /// names and any translation), the latest summary, decisions, actions
    /// (with owner, due date and status) and the user's notes.
    pub fn passages(&self, meeting_id: &str) -> Result<Vec<Passage>> {
        let mut out = Vec::new();
        let speakers = self.speakers(meeting_id)?;
        let name = |id: &Option<String>| {
            id.as_ref()
                .and_then(|id| speakers.iter().find(|s| &s.id == id))
                .map(|s| s.display_name.clone().unwrap_or_else(|| s.label.clone()))
        };
        let lines = self.transcript(meeting_id)?;
        let mut i = 0;
        while i < lines.len() {
            let first = &lines[i];
            let mut text = String::new();
            let mut j = i;
            while j < lines.len() && (j == i || (text.chars().count() < WINDOW_CHARS && lines[j].end_ms - first.start_ms <= WINDOW_MS)) {
                let l = &lines[j];
                if !text.is_empty() {
                    text.push('\n');
                }
                if let Some(n) = name(&l.speaker_id) {
                    text.push_str(&n);
                    text.push_str(": ");
                }
                text.push_str(l.text.trim());
                if let Some(t) = l.translated_text.as_deref().filter(|t| !t.trim().is_empty()) {
                    text.push_str(" (");
                    text.push_str(t.trim());
                    text.push(')');
                }
                j += 1;
            }
            out.push(Passage { kind: "line".into(), ref_id: first.id.clone(), start_ms: Some(first.start_ms), end_ms: Some(lines[j - 1].end_ms), text });
            // Windows overlap by one line so an answer split across a
            // boundary is still found whole.
            i = if j - i > 2 { j - 1 } else { j };
        }

        if let Some(s) = self.latest_summary(meeting_id)? {
            let p = &s.payload;
            let text = |v: &serde_json::Value, f: &str| v.get(f).and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
            let list = |f: &str| p.get(f).and_then(|x| x.as_array()).cloned().unwrap_or_default();
            // Your edited version, when you've edited the summary.
            let edited = text(p, "document");
            let mut body = if edited.is_empty() { text(p, "summary") } else { edited.clone() };
            for t in list("topics").into_iter().filter(|_| edited.is_empty()) {
                body.push_str(&format!("\nTopic: {} — {}", text(&t, "title"), text(&t, "description")));
            }
            for (field, label) in [("blockers", "Blocker"), ("open_questions", "Open question"), ("follow_ups", "Follow-up")] {
                for n in list(field).into_iter().filter(|_| edited.is_empty()) {
                    body.push_str(&format!("\n{label}: {}", text(&n, "description")));
                }
            }
            if !body.trim().is_empty() {
                out.push(Passage { kind: "summary".into(), ref_id: s.id.clone(), start_ms: None, end_ms: None, text: body.trim().to_string() });
            }
        }
        for d in self.decisions(meeting_id)? {
            let status = if d.status == "confirmed" { "Decision" } else { "Proposed decision" };
            out.push(Passage { kind: "decision".into(), ref_id: d.id, start_ms: None, end_ms: None, text: format!("{status}: {}", d.description) });
        }
        for a in self.list_actions(Some(meeting_id))? {
            let mut t = format!("Action item: {}", a.title);
            t.push_str(&format!(" · owner: {}", a.owner.as_deref().unwrap_or("not given")));
            t.push_str(&format!(" · due: {}", a.due_date.as_deref().unwrap_or("not given")));
            t.push_str(&format!(" · status: {}", a.status));
            if !a.confirmed {
                t.push_str(" · suggested by Wisp AI, not confirmed");
            }
            out.push(Passage { kind: "action".into(), ref_id: a.id, start_ms: None, end_ms: None, text: t });
        }
        let notes = self.get_notes(meeting_id)?.body_md;
        let mut chunk = String::new();
        for para in notes.split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
            if !chunk.is_empty() && chunk.chars().count() + para.chars().count() > WINDOW_CHARS {
                out.push(Passage { kind: "notes".into(), ref_id: meeting_id.into(), start_ms: None, end_ms: None, text: std::mem::take(&mut chunk) });
            }
            if !chunk.is_empty() {
                chunk.push_str("\n\n");
            }
            chunk.push_str(para);
        }
        if !chunk.is_empty() {
            out.push(Passage { kind: "notes".into(), ref_id: meeting_id.into(), start_ms: None, end_ms: None, text: chunk });
        }
        Ok(out)
    }

    /// The meeting a speaker, transcript line, decision or action belongs to.
    pub fn meeting_of(&self, kind: &str, id: &str) -> Result<Option<String>> {
        let table = match kind {
            "speaker" => "speakers",
            "segment" => "transcript_segments",
            "decision" => "decisions",
            "action" => "action_items",
            _ => return Err(StorageError::Invalid(format!("unknown item kind {kind}"))),
        };
        Ok(self
            .conn
            .query_row(&format!("SELECT meeting_id FROM {table} WHERE id = ?1"), [id], |r| r.get::<_, Option<String>>(0))
            .optional()?
            .flatten())
    }

    /// A fingerprint of `passages`, to tell whether the index is current.
    pub fn passages_signature(passages: &[Passage]) -> String {
        fnv(passages)
    }

    /// The model and signature a meeting was last indexed with.
    pub fn index_state(&self, meeting_id: &str) -> Result<Option<(String, String)>> {
        Ok(self
            .conn
            .query_row("SELECT model, signature FROM search_index_state WHERE meeting_id = ?1", [meeting_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?)
    }

    /// The stored vector of each passage text of a meeting, so unchanged
    /// passages are not embedded again.
    pub fn stored_vectors(&self, meeting_id: &str) -> Result<std::collections::HashMap<String, Vec<f32>>> {
        let mut stmt = self.conn.prepare(
            "SELECT p.text, v.embedding FROM search_passages p JOIN search_vec v ON v.rowid = p.id WHERE p.meeting_id = ?1",
        )?;
        let rows = stmt
            .query_map([meeting_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows
            .into_iter()
            .map(|(t, b)| (t, b.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect()))
            .collect())
    }

    /// Replaces a meeting's passages and vectors.
    pub fn save_index(&self, meeting_id: &str, model: &str, signature: &str, items: &[(Passage, Vec<f32>)]) -> Result<()> {
        if let Some((_, v)) = items.iter().find(|(_, v)| v.len() != SEARCH_DIMS) {
            return Err(StorageError::Invalid(format!("a search vector has {} values, not {SEARCH_DIMS}", v.len())));
        }
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM search_passages WHERE meeting_id = ?1", [meeting_id])?;
        {
            let mut ins = tx.prepare("INSERT INTO search_passages (meeting_id, kind, ref_id, start_ms, end_ms, text) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
            let mut vec = tx.prepare("INSERT INTO search_vec (rowid, embedding) VALUES (?1, ?2)")?;
            for (p, v) in items {
                ins.execute(params![meeting_id, p.kind, p.ref_id, p.start_ms, p.end_ms, p.text])?;
                vec.execute(params![tx.last_insert_rowid(), blob(v)])?;
            }
        }
        tx.execute(
            "INSERT INTO search_index_state (meeting_id, model, signature, passages, indexed_at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (meeting_id) DO UPDATE SET model = excluded.model, signature = excluded.signature,
                 passages = excluded.passages, indexed_at = excluded.indexed_at",
            params![meeting_id, model, signature, items.len() as i64, now()],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Meetings with a transcript that are not indexed with `model` yet
    /// (newest first). Meetings indexed with another model count as missing.
    pub fn meetings_to_index(&self, model: &str) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT m.id FROM meetings m LEFT JOIN search_index_state s ON s.meeting_id = m.id
             WHERE m.status IN ('completed', 'recovered')
               AND EXISTS (SELECT 1 FROM transcript_segments t WHERE t.meeting_id = m.id)
               AND (s.meeting_id IS NULL OR s.model <> ?1)
             ORDER BY m.started_at DESC",
        )?;
        let ids = stmt.query_map([model], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
        Ok(ids)
    }

    /// How many meetings are indexed with `model`, and how many passages.
    pub fn index_stats(&self, model: &str) -> Result<(i64, i64)> {
        Ok(self.conn.query_row(
            "SELECT count(*), coalesce(sum(passages), 0) FROM search_index_state WHERE model = ?1",
            [model],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    }

    /// Forgets every vector (the user turned search by meaning off or
    /// removed the model).
    pub fn clear_semantic_index(&self) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM search_passages", [])?;
        tx.execute("DELETE FROM search_index_state", [])?;
        tx.commit()?;
        Ok(())
    }

    /// The indexed passage a keyword hit falls in (the transcript window
    /// around a line, or the same item), for Ask AI.
    pub fn passage_for(&self, hit: &SearchHit) -> Result<Option<PassageHit>> {
        let cols = "p.id, p.meeting_id, m.title, m.started_at, p.kind, p.ref_id, p.start_ms, p.end_ms, p.text";
        let map = |r: &rusqlite::Row| {
            Ok(PassageHit {
                id: r.get(0)?,
                meeting_id: r.get(1)?,
                meeting_title: r.get(2)?,
                started_at: r.get(3)?,
                passage: Passage { kind: r.get(4)?, ref_id: r.get(5)?, start_ms: r.get(6)?, end_ms: r.get(7)?, text: r.get(8)? },
                distance: 1.0,
            })
        };
        let from = "FROM search_passages p JOIN meetings m ON m.id = p.meeting_id WHERE p.meeting_id = ?1";
        let found = match hit.kind.as_str() {
            "line" => self
                .conn
                .query_row(
                    &format!("SELECT {cols} {from} AND p.kind = 'line' AND p.start_ms <= ?2 AND p.end_ms >= ?2 ORDER BY p.start_ms DESC LIMIT 1"),
                    params![hit.meeting_id, hit.start_ms.unwrap_or(0)],
                    map,
                )
                .optional()?,
            "decision" | "action" | "summary" => self
                .conn
                .query_row(&format!("SELECT {cols} {from} AND p.kind = ?2 AND p.ref_id = ?3"), params![hit.meeting_id, hit.kind, hit.ref_id], map)
                .optional()?,
            "notes" => self.conn.query_row(&format!("SELECT {cols} {from} AND p.kind = 'notes' LIMIT 1"), params![hit.meeting_id], map).optional()?,
            _ => None,
        };
        Ok(found)
    }

    /// Passages nearest in meaning to `query` (a normalised query vector),
    /// with the same filters as keyword search.
    pub fn semantic_search(&self, query: &[f32], q: &SearchQuery, limit: usize) -> Result<Vec<PassageHit>> {
        if query.len() != SEARCH_DIMS {
            return Err(StorageError::Invalid(format!("the query vector has {} values, not {SEARCH_DIMS}", query.len())));
        }
        let limit = limit.clamp(1, 200);
        let cols = "p.id, p.meeting_id, m.title, m.started_at, p.kind, p.ref_id, p.start_ms, p.end_ms, p.text";
        let mut filters = String::new();
        let mut args: Vec<rusqlite::types::Value> = vec![blob(query).into()];
        if !q.include_archived {
            filters.push_str(" AND m.archived = 0");
        }
        if let Some(from) = &q.from {
            filters.push_str(" AND m.started_at >= ?");
            args.push(from.clone().into());
        }
        if let Some(to) = &q.to {
            filters.push_str(" AND m.started_at <= ?");
            args.push(to.clone().into());
        }
        let sql = if let Some(id) = &q.meeting_id {
            // One meeting: compare with each of its passages.
            args.push(id.clone().into());
            format!(
                "SELECT {cols}, vec_distance_cosine(v.embedding, ?1) AS d
                 FROM search_passages p JOIN search_vec v ON v.rowid = p.id JOIN meetings m ON m.id = p.meeting_id
                 WHERE 1 = 1{filters} AND p.meeting_id = ? ORDER BY d LIMIT {limit}"
            )
        } else {
            // Everything: nearest neighbours first, then the filters, so ask
            // for more than needed.
            let k = (limit * 6).clamp(60, 1000);
            format!(
                "WITH knn AS (SELECT rowid, distance FROM search_vec WHERE embedding MATCH ?1 AND k = {k})
                 SELECT {cols}, knn.distance AS d
                 FROM knn JOIN search_passages p ON p.id = knn.rowid JOIN meetings m ON m.id = p.meeting_id
                 WHERE 1 = 1{filters} ORDER BY d LIMIT {limit}"
            )
        };
        let mut stmt = self.conn.prepare(&sql)?;
        let hits = stmt
            .query_map(rusqlite::params_from_iter(args), |r| {
                Ok(PassageHit {
                    id: r.get(0)?,
                    meeting_id: r.get(1)?,
                    meeting_title: r.get(2)?,
                    started_at: r.get(3)?,
                    passage: Passage { kind: r.get(4)?, ref_id: r.get(5)?, start_ms: r.get(6)?, end_ms: r.get(7)?, text: r.get(8)? },
                    distance: r.get::<_, f64>(9)? as f32,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(hits)
    }
}

/// Passages farther than this (cosine distance) are not shown as search
/// results: they share little meaning with the query.
pub const MAX_SEARCH_DISTANCE: f32 = 0.57;

/// Hybrid results (FR-15.03): keyword and meaning hits fused by reciprocal
/// rank. A keyword hit on a line inside a matching transcript window, or on
/// the same item, becomes one result matched by "both".
pub fn merge_hits(keyword: Vec<SearchHit>, semantic: &[PassageHit], query: &str, limit: usize) -> Vec<SearchHit> {
    const K: f32 = 60.0;
    let terms = search_terms(query);
    let mut scored: Vec<(f32, SearchHit)> = keyword.into_iter().enumerate().map(|(i, h)| (1.0 / (K + i as f32), h)).collect();
    let n_keyword = scored.len();
    let covers = |p: &PassageHit, h: &SearchHit| {
        h.meeting_id == p.meeting_id
            && if p.passage.kind == "line" {
                h.kind == "line" && h.start_ms.zip(p.passage.start_ms.zip(p.passage.end_ms)).is_some_and(|(t, (a, b))| t >= a && t <= b)
            } else {
                h.kind == p.passage.kind && (h.ref_id == p.passage.ref_id || p.passage.kind == "notes")
            }
    };
    for (rank, p) in semantic.iter().filter(|p| p.distance <= MAX_SEARCH_DISTANCE).enumerate() {
        let score = 1.0 / (K + rank as f32);
        // Found by its words too: one result, matched by both.
        if let Some((s, h)) = scored[..n_keyword].iter_mut().find(|(_, h)| covers(p, h)) {
            *s += score;
            h.matched = "both".into();
            continue;
        }
        let (snip, highlights) = snippet(&p.passage.text, &terms);
        scored.push((
            score,
            SearchHit {
                kind: p.passage.kind.clone(),
                meeting_id: p.meeting_id.clone(),
                meeting_title: p.meeting_title.clone(),
                started_at: p.started_at.clone(),
                ref_id: p.passage.ref_id.clone(),
                start_ms: p.passage.start_ms,
                snippet: snip,
                highlights,
                matched: "meaning".into(),
            },
        ));
    }
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    scored.into_iter().take(limit).map(|(_, h)| h).collect()
}
