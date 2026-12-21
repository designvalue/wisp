//! What an export is made from. The app fills this from the database; this
//! crate never reads storage itself, so every format is testable offline.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingExport {
    pub id: String,
    pub title: String,
    /// RFC 3339 start time, kept as stored.
    pub started_at: String,
    /// Human date, e.g. "Fri 18 Dec 2026, 14:50" (formatted by the app).
    pub date_label: String,
    pub duration_ms: i64,
    pub lines: Vec<Line>,
    /// Language of `Line::translated`, when the meeting was translated.
    pub translation_language: Option<String>,
    pub intel: Option<Intel>,
    pub decisions: Vec<Decision>,
    pub actions: Vec<Action>,
    pub notes_md: String,
    pub recordings: Vec<Recording>,
    pub app_version: String,
    /// Translated summary texts (into `translation_language`) by key:
    /// `summary`, `topic.<i>.title`, `topic.<i>.description`, `blocker.<i>`,
    /// `question.<i>`, `followup.<i>`. Decisions and actions carry theirs.
    #[serde(default)]
    pub intel_translations: std::collections::HashMap<String, String>,
    /// Who recorded the meeting, from their profile: "Name" or
    /// "Name <email>". `None` when no name is set.
    #[serde(default)]
    pub recorded_by: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub id: String,
    pub start_ms: i64,
    pub end_ms: i64,
    /// Display name or "Speaker N"; `None` when speakers were not labelled.
    pub speaker: Option<String>,
    pub channel: String,
    pub language: Option<String>,
    pub text: String,
    pub translated: Option<String>,
    pub edited: bool,
    pub overlap: bool,
    pub confidence: Option<f32>,
}

/// The parts of a saved summary (schema 1.0) that exports use.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Intel {
    pub schema_version: String,
    pub title: String,
    pub summary: String,
    pub topics: Vec<Topic>,
    pub blockers: Vec<Note>,
    pub open_questions: Vec<Note>,
    pub follow_ups: Vec<Note>,
    /// The user's edited version of the summary (Markdown), if any. It
    /// replaces the generated overview, decisions and notes in exports.
    pub document: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Topic {
    pub title: String,
    pub description: String,
    pub source_segment_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    pub description: String,
    pub source_segment_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    pub description: String,
    /// "confirmed" (agreed) or "suggested" (proposed).
    pub status: String,
    pub source_segment_ids: Vec<String>,
    /// Machine translation of `description`, if any.
    #[serde(default)]
    pub translated: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    pub title: String,
    pub owner: Option<String>,
    /// As stored: an ISO date the user picked, or the words said ("Thursday").
    pub due: Option<String>,
    pub status: String,
    /// "ai" or "user".
    pub origin: String,
    pub confirmed: bool,
    pub source_segment_ids: Vec<String>,
    /// Machine translation of `title`, if any.
    #[serde(default)]
    pub translated_title: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recording {
    /// "microphone" or "system".
    pub channel: String,
    pub path: PathBuf,
    /// False once retention deleted the audio: it is never recreated.
    pub retained: bool,
}

/// Choices that apply to every artifact of one export.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Options {
    pub timestamps: bool,
    pub speakers: bool,
    /// Use the translation instead of the original text where one exists.
    pub translated: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { timestamps: true, speakers: true, translated: false }
    }
}

impl MeetingExport {
    pub fn line(&self, id: &str) -> Option<&Line> {
        self.lines.iter().find(|l| l.id == id)
    }

    /// Clock times of the cited lines, e.g. ["1:03", "4:12"]; unknown ids
    /// (lines edited away) are left out rather than guessed.
    pub fn times(&self, ids: &[String]) -> Vec<String> {
        ids.iter().filter_map(|id| self.line(id)).map(|l| clock(l.start_ms)).collect()
    }

    /// Distinct speakers in order of first appearance.
    pub fn speakers(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for s in self.lines.iter().filter_map(|l| l.speaker.clone()) {
            if !out.contains(&s) {
                out.push(s);
            }
        }
        out
    }

    pub fn has_translation(&self) -> bool {
        self.translation_language.is_some() && self.lines.iter().any(|l| l.translated.is_some())
    }

    /// The summary, decisions or actions have a translation.
    pub fn has_intel_translation(&self) -> bool {
        self.translation_language.is_some()
            && (!self.intel_translations.is_empty()
                || self.decisions.iter().any(|d| d.translated.is_some())
                || self.actions.iter().any(|a| a.translated_title.is_some()))
    }

    /// A copy whose summary, decision and action texts are in the
    /// translation, and how many texts had none (they stay as they were).
    /// Owners, deadlines, statuses and evidence are unchanged.
    pub fn in_translation(&self) -> (MeetingExport, usize) {
        let mut m = self.clone();
        let mut missing = 0;
        let mut tr = |key: String, text: &mut String| {
            if text.trim().is_empty() {
                return;
            }
            match self.intel_translations.get(&key) {
                Some(t) => *text = t.clone(),
                None => missing += 1,
            }
        };
        if let Some(i) = m.intel.as_mut() {
            tr("summary".into(), &mut i.summary);
            for (n, t) in i.topics.iter_mut().enumerate() {
                tr(format!("topic.{n}.title"), &mut t.title);
                tr(format!("topic.{n}.description"), &mut t.description);
            }
            for (list, key) in [(&mut i.blockers, "blocker"), (&mut i.open_questions, "question"), (&mut i.follow_ups, "followup")] {
                for (n, note) in list.iter_mut().enumerate() {
                    tr(format!("{key}.{n}"), &mut note.description);
                }
            }
        }
        for d in &mut m.decisions {
            match d.translated.take() {
                Some(t) => d.description = t,
                None => missing += 1,
            }
        }
        for a in &mut m.actions {
            match a.translated_title.take() {
                Some(t) => a.title = t,
                None => missing += 1,
            }
        }
        (m, missing)
    }
}

/// "m:ss" or "h:mm:ss", matching the app.
pub fn clock(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    let (h, m, s) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

pub fn duration_label(ms: i64) -> String {
    if ms < 59_500 {
        return format!("{} s", (ms.max(0) + 500) / 1000);
    }
    let mins = (ms.max(0) + 30_000) / 60_000;
    if mins >= 60 {
        format!("{} h {} min", mins / 60, mins % 60)
    } else {
        format!("{} min", mins.max(1))
    }
}

/// A file name that is safe on every OS: no separators, reserved characters
/// or control characters, no leading dots, at most 80 characters.
pub fn safe_name(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '-' } else { c })
        .collect();
    let trimmed = cleaned.trim().trim_start_matches('.').trim();
    let mut out: String = trimmed.chars().take(80).collect();
    out = out.trim_end_matches(['.', ' ']).to_string();
    if out.is_empty() {
        "Meeting".into()
    } else {
        out
    }
}
