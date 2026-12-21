//! Remembered voices (ADR 0014). When the user names a speaker, the
//! speaker's voiceprint is kept under that name; in later meetings a speaker
//! whose voice clearly matches is named the same, marked `recognized` so the
//! app can show it was Wisp's match and the user can correct it. A name is
//! only ever set from a voice the user named before, never guessed.

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::{new_id, now, Db, Result};

/// A speaker is named after a remembered voice only when the match is at
/// least this close (cosine similarity of voiceprints)…
pub const RECOGNIZE_SIMILARITY: f32 = 0.65;
/// …and clearly closer than the next remembered voice.
pub const RECOGNIZE_MARGIN: f32 = 0.1;
/// A remembered voice blends in new meetings, but old ones keep this much
/// weight at most, so it can follow a changing microphone.
const MAX_SAMPLES: i64 = 20;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RememberedVoice {
    pub id: String,
    pub name: String,
    /// How many times the user named this voice.
    pub samples: i64,
    pub updated_at: String,
}

pub(crate) fn to_blob(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

pub(crate) fn from_blob(b: &[u8]) -> Vec<f32> {
    b.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect()
}

fn unit(mut v: Vec<f32>) -> Vec<f32> {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0.0 {
        v.iter_mut().for_each(|x| *x /= n);
    }
    v
}

fn similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let (a, b) = (unit(a.to_vec()), unit(b.to_vec()));
    a.iter().zip(&b).map(|(x, y)| x * y).sum()
}

/// Which speaker gets which remembered voice: `(speaker, voice)` pairs. Each
/// voice names at most one speaker of a meeting, and only a close, clear match
/// counts; anyone else stays unnamed.
pub fn assign(speakers: &[Vec<f32>], voices: &[Vec<f32>]) -> Vec<(usize, usize)> {
    let mut candidates: Vec<(usize, usize, f32)> = Vec::new();
    for (si, s) in speakers.iter().enumerate() {
        let mut scores: Vec<(usize, f32)> = voices.iter().enumerate().map(|(vi, v)| (vi, similarity(s, v))).collect();
        scores.sort_by(|a, b| b.1.total_cmp(&a.1));
        let Some(&(vi, best)) = scores.first() else { continue };
        let second = scores.get(1).map(|x| x.1).unwrap_or(0.0);
        if best >= RECOGNIZE_SIMILARITY && best - second >= RECOGNIZE_MARGIN {
            candidates.push((si, vi, best));
        }
    }
    candidates.sort_by(|a, b| b.2.total_cmp(&a.2));
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (si, vi, _) in candidates {
        if !out.iter().any(|&(s, v)| s == si || v == vi) {
            out.push((si, vi));
        }
    }
    out
}

impl Db {
    pub fn remembered_voices(&self) -> Result<Vec<RememberedVoice>> {
        let mut stmt = self.conn.prepare("SELECT id, name, samples, updated_at FROM voices ORDER BY name COLLATE NOCASE")?;
        let rows = stmt
            .query_map([], |r| Ok(RememberedVoice { id: r.get(0)?, name: r.get(1)?, samples: r.get(2)?, updated_at: r.get(3)? }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn forget_voice(&self, id: &str) -> Result<()> {
        self.conn.execute("DELETE FROM voices WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn forget_all_voices(&self) -> Result<()> {
        self.conn.execute("DELETE FROM voices", [])?;
        Ok(())
    }

    /// Keeps a named speaker's voice under its name (blending it into the
    /// voice already kept under that name). False when the speaker has no
    /// name or no voiceprint (too little clear speech, or an older meeting).
    pub fn remember_voice(&self, speaker_id: &str) -> Result<bool> {
        let row: Option<(Option<Vec<u8>>, Option<String>)> = self
            .conn
            .query_row("SELECT voice, display_name FROM speakers WHERE id = ?1", [speaker_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let Some((Some(blob), Some(name))) = row else { return Ok(false) };
        let name = name.trim().to_string();
        let voice = from_blob(&blob);
        if name.is_empty() || voice.is_empty() {
            return Ok(false);
        }
        let existing: Option<(String, Vec<u8>, i64)> = self
            .conn
            .query_row("SELECT id, embedding, samples FROM voices WHERE name = ?1 COLLATE NOCASE", [&name], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()?;
        let ts = now();
        match existing {
            Some((id, old, samples)) => {
                let old = unit(from_blob(&old));
                let blended = if old.len() == voice.len() {
                    let w = samples.min(MAX_SAMPLES) as f32;
                    let new = unit(voice);
                    unit(old.iter().zip(&new).map(|(o, n)| o * w + n).collect())
                } else {
                    unit(voice) // a different voice model: start again
                };
                self.conn.execute(
                    "UPDATE voices SET embedding = ?2, samples = samples + 1, updated_at = ?3 WHERE id = ?1",
                    params![id, to_blob(&blended), ts],
                )?;
            }
            None => {
                self.conn.execute(
                    "INSERT INTO voices (id, name, embedding, samples, created_at, updated_at) VALUES (?1, ?2, ?3, 1, ?4, ?4)",
                    params![new_id(), name, to_blob(&unit(voice)), ts],
                )?;
            }
        }
        Ok(true)
    }

    /// Names the meeting's unnamed speakers whose voices clearly match a
    /// remembered voice. Names the user gave are never changed, and a name
    /// already used in the meeting is not given twice. Returns how many.
    pub fn recognize_speakers(&self, meeting_id: &str) -> Result<usize> {
        let voices: Vec<(String, Vec<f32>)> = {
            let mut stmt = self.conn.prepare("SELECT name, embedding FROM voices")?;
            let rows = stmt
                .query_map([], |r| Ok((r.get::<_, String>(0)?, from_blob(&r.get::<_, Vec<u8>>(1)?))))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        };
        if voices.is_empty() {
            return Ok(0);
        }
        let mut stmt = self.conn.prepare("SELECT id, voice, display_name FROM speakers WHERE meeting_id = ?1")?;
        let rows = stmt
            .query_map([meeting_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<Vec<u8>>>(1)?, r.get::<_, Option<String>>(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let taken: Vec<String> = rows.iter().filter_map(|r| r.2.as_ref().map(|n| n.to_lowercase())).collect();
        let open: Vec<(String, Vec<f32>)> =
            rows.into_iter().filter(|r| r.2.is_none()).filter_map(|(id, v, _)| v.map(|v| (id, from_blob(&v)))).collect();
        let usable: Vec<&(String, Vec<f32>)> = voices.iter().filter(|(n, _)| !taken.contains(&n.to_lowercase())).collect();
        let pairs = assign(
            &open.iter().map(|o| o.1.clone()).collect::<Vec<_>>(),
            &usable.iter().map(|v| v.1.clone()).collect::<Vec<_>>(),
        );
        for &(s, v) in &pairs {
            self.conn.execute(
                "UPDATE speakers SET display_name = ?2, recognized = 1, name_source = 'voice' WHERE id = ?1 AND display_name IS NULL",
                params![open[s].0, usable[v].0],
            )?;
        }
        Ok(pairs.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_close_clear_matches_are_named_once() {
        let voices = vec![vec![1.0, 0.0, 0.0], vec![0.0, 1.0, 0.0], vec![0.7, 0.7, 0.0]];
        let speakers = vec![
            vec![0.0, 0.98, 0.1], // voice 1
            vec![0.1, 0.0, 1.0],  // nobody known
            vec![0.9, 0.5, 0.0],  // between voice 0 and voice 2: unclear
            vec![0.0, 0.9, 0.2],  // voice 1 again, but it is already used
        ];
        assert_eq!(assign(&speakers, &voices), vec![(0, 1)]);
    }

    #[test]
    fn blobs_round_trip() {
        let v = vec![0.25f32, -1.5, 3.0];
        assert_eq!(from_blob(&to_blob(&v)), v);
    }
}
