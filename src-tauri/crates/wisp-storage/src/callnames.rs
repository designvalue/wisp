//! Names from the call app: who Teams, Zoom… showed in the call, and when
//! they showed someone talking. After transcription these name the call's
//! speakers, but only where the evidence is clear; otherwise "Speaker N" stays.

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::{Db, Result};

/// The call app showed `name` talking from `start_ms` to `end_ms` (recording time).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Talking {
    pub name: String,
    pub start_ms: i64,
    pub end_ms: i64,
}

/// The call app's "talking" mark can lag or lead the sound a little.
const PAD_MS: i64 = 500;
/// A name needs at least this much of a speaker's talk to back it…
const MIN_OVERLAP_MS: i64 = 4_000;
/// …and this share of everything that speaker said.
const MIN_SHARE: f64 = 0.5;
/// A speaker named because they were the only other person in the call must
/// have said at least this much.
const MIN_ONLY_PERSON_MS: i64 = 4_000;

fn overlap(a: (i64, i64), b: (i64, i64)) -> i64 {
    (a.1.min(b.1) - a.0.max(b.0)).max(0)
}

/// Picks names for the call's speakers. `speakers`: each speaker's lines
/// (start, end); `people`: everyone the call app showed (not you).
/// Returns (speaker index, name) pairs; each speaker and each name at most once.
pub fn assign(speakers: &[Vec<(i64, i64)>], talking: &[Talking], people: &[String]) -> Vec<(usize, String)> {
    let mut names: Vec<String> = Vec::new();
    for t in talking {
        if !names.iter().any(|n| n.eq_ignore_ascii_case(&t.name)) {
            names.push(t.name.clone());
        }
    }
    let mut candidates: Vec<(i64, usize, usize)> = Vec::new();
    for (s, lines) in speakers.iter().enumerate() {
        let said: i64 = lines.iter().map(|l| (l.1 - l.0).max(0)).sum();
        if said <= 0 {
            continue;
        }
        for (n, name) in names.iter().enumerate() {
            let backed: i64 = lines
                .iter()
                .map(|&l| {
                    talking
                        .iter()
                        .filter(|t| t.name.eq_ignore_ascii_case(name))
                        .map(|t| overlap(l, (t.start_ms - PAD_MS, t.end_ms + PAD_MS)))
                        .sum::<i64>()
                        .min(l.1 - l.0)
                })
                .sum();
            if backed >= MIN_OVERLAP_MS && backed as f64 >= MIN_SHARE * said as f64 {
                candidates.push((backed, s, n));
            }
        }
    }
    candidates.sort_by_key(|a| std::cmp::Reverse(a.0));
    let mut out: Vec<(usize, String)> = Vec::new();
    let mut used_names: Vec<usize> = Vec::new();
    for (_, s, n) in candidates {
        if out.iter().any(|o| o.0 == s) || used_names.contains(&n) {
            continue;
        }
        used_names.push(n);
        out.push((s, names[n].clone()));
    }
    // A call with exactly one other person and one voice on the call: that
    // voice is theirs.
    if out.is_empty() && speakers.len() == 1 && people.len() == 1 {
        let said: i64 = speakers[0].iter().map(|l| (l.1 - l.0).max(0)).sum();
        if said >= MIN_ONLY_PERSON_MS {
            out.push((0, people[0].clone()));
        }
    }
    out
}

impl Db {
    /// Keeps what the call app showed during this meeting's recording.
    pub fn save_call_names(&self, meeting_id: &str, app: &str, people: &[String], talking: &[Talking]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM call_people WHERE meeting_id = ?1", [meeting_id])?;
        tx.execute("DELETE FROM call_talking WHERE meeting_id = ?1", [meeting_id])?;
        for p in people {
            tx.execute("INSERT OR IGNORE INTO call_people (meeting_id, name, app) VALUES (?1, ?2, ?3)", params![meeting_id, p, app])?;
        }
        for t in talking {
            tx.execute(
                "INSERT INTO call_talking (meeting_id, name, start_ms, end_ms) VALUES (?1, ?2, ?3, ?4)",
                params![meeting_id, t.name, t.start_ms, t.end_ms],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Everyone the call app showed in this meeting (not you).
    pub fn call_people(&self, meeting_id: &str) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare("SELECT name FROM call_people WHERE meeting_id = ?1 ORDER BY rowid")?;
        let rows = stmt.query_map([meeting_id], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
        Ok(rows)
    }

    fn call_talking(&self, meeting_id: &str) -> Result<Vec<Talking>> {
        let mut stmt = self.conn.prepare("SELECT name, start_ms, end_ms FROM call_talking WHERE meeting_id = ?1 ORDER BY start_ms")?;
        let rows = stmt
            .query_map([meeting_id], |r| Ok(Talking { name: r.get(0)?, start_ms: r.get(1)?, end_ms: r.get(2)? }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Names the call's unnamed speakers from what the call app showed.
    /// Names already in the meeting (typed, or recognised by voice) are never
    /// changed or given twice. Returns how many were named.
    pub fn name_speakers_from_call(&self, meeting_id: &str) -> Result<usize> {
        let people = self.call_people(meeting_id)?;
        let talking = self.call_talking(meeting_id)?;
        if people.is_empty() && talking.is_empty() {
            return Ok(0);
        }
        let speakers = self.speakers(meeting_id)?;
        let taken: Vec<String> = speakers.iter().filter_map(|s| s.display_name.as_ref().map(|n| n.to_lowercase())).collect();
        let call: Vec<&crate::Speaker> = speakers.iter().filter(|s| s.channel == "system").collect();
        let mut lines: Vec<Vec<(i64, i64)>> = vec![Vec::new(); call.len()];
        {
            let mut stmt = self
                .conn
                .prepare("SELECT speaker_id, start_ms, end_ms FROM transcript_segments WHERE meeting_id = ?1 AND channel = 'system'")?;
            let rows = stmt
                .query_map([meeting_id], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for (id, a, b) in rows {
                if let Some(i) = call.iter().position(|s| Some(&s.id) == id.as_ref()) {
                    lines[i].push((a, b));
                }
            }
        }
        let talking: Vec<Talking> = talking.into_iter().filter(|t| !taken.contains(&t.name.to_lowercase())).collect();
        let people: Vec<String> = people.into_iter().filter(|p| !taken.contains(&p.to_lowercase())).collect();
        let mut named = 0;
        for (i, name) in assign(&lines, &talking, &people) {
            if call[i].display_name.is_some() {
                continue;
            }
            named += self.conn.execute(
                "UPDATE speakers SET display_name = ?2, recognized = 1, name_source = 'call' WHERE id = ?1 AND display_name IS NULL",
                params![call[i].id, name],
            )?;
        }
        Ok(named)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(name: &str, a: i64, b: i64) -> Talking {
        Talking { name: name.into(), start_ms: a, end_ms: b }
    }

    #[test]
    fn names_the_voice_the_app_showed_talking() {
        let speakers = vec![vec![(0, 6_000), (20_000, 26_000)], vec![(8_000, 18_000)]];
        let talking = vec![t("Priya Raman", 200, 5_800), t("Priya Raman", 20_400, 25_000), t("Arun", 8_300, 17_500)];
        let mut got = assign(&speakers, &talking, &[]);
        got.sort();
        assert_eq!(got, vec![(0, "Priya Raman".to_string()), (1, "Arun".to_string())]);
    }

    #[test]
    fn weak_or_mixed_evidence_names_no_one() {
        // Only 2 s of 20 s matched: not enough.
        let speakers = vec![vec![(0, 20_000)]];
        assert!(assign(&speakers, &[t("Priya", 0, 2_000)], &[]).is_empty());
        // Two people each shown for half: neither reaches a clear majority alone… the larger wins only above half.
        let speakers = vec![vec![(0, 20_000)]];
        let talking = vec![t("Priya", 0, 9_000), t("Arun", 9_000, 20_000)];
        assert_eq!(assign(&speakers, &talking, &[]), vec![(0, "Arun".to_string())]);
        let talking = vec![t("Priya", 0, 8_000), t("Arun", 12_000, 20_000)];
        assert!(assign(&speakers, &talking, &[]).is_empty());
    }

    #[test]
    fn one_name_goes_to_one_speaker() {
        // Diarization split Priya in two: only the larger part gets the name.
        let speakers = vec![vec![(0, 10_000)], vec![(10_000, 16_000)]];
        let talking = vec![t("Priya", 0, 16_000)];
        assert_eq!(assign(&speakers, &talking, &[]), vec![(0, "Priya".to_string())]);
    }

    #[test]
    fn the_only_other_person_in_the_call() {
        let speakers = vec![vec![(0, 3_000), (5_000, 9_000)]];
        assert_eq!(assign(&speakers, &[], &["Priya".to_string()]), vec![(0, "Priya".to_string())]);
        // Two people shown, or two voices: no guess.
        assert!(assign(&speakers, &[], &["Priya".to_string(), "Arun".to_string()]).is_empty());
        let two = vec![vec![(0, 5_000)], vec![(6_000, 12_000)]];
        assert!(assign(&two, &[], &["Priya".to_string()]).is_empty());
        // Too little said.
        assert!(assign(&[vec![(0, 2_000)]], &[], &["Priya".to_string()]).is_empty());
    }
}
