//! Transcripts from other apps (Zoom, Teams, Meet, Otter…): pasted text or a
//! .txt / .vtt / .srt file becomes a meeting with a transcript, then gets a
//! summary and suggested actions like a recorded one. No audio is involved.
//!
//! Speaker names come from the text itself ("Priya: …"); lines without one
//! stay unattributed. Times come from the text when it has them, otherwise
//! they are estimated from the words so lines keep their order.

use tauri::{AppHandle, Emitter, Manager};
use wisp_storage::{NewSegment, NewSpeaker, SOURCE_IMPORT};

use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Imported text over this size is refused (a long all-day transcript is ~1 MB).
pub const MAX_BYTES: usize = 4 * 1024 * 1024;
/// Estimated speaking pace for text without times.
const MS_PER_WORD: i64 = 400;

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub start_ms: Option<i64>,
    pub speaker: Option<String>,
    pub text: String,
}

/// Parses a transcript in any of the common shapes into lines.
pub fn parse(text: &str) -> Vec<Line> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let mut out: Vec<Line> = Vec::new();
    // Time and speaker from a heading line ("Priya Sharma  0:01", a subtitle cue).
    let mut cue_time: Option<i64> = None;
    let mut cue_speaker: Option<String> = None;
    let subtitles = text.contains("-->");

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            cue_time = None;
            if !subtitles {
                cue_speaker = None;
            }
            continue;
        }
        if line == "WEBVTT" || line.starts_with("NOTE ") || line.starts_with("STYLE") || line.starts_with("Kind:") || line.starts_with("Language:") {
            continue;
        }
        if subtitles {
            if let Some((a, _)) = line.split_once("-->") {
                cue_time = clock(a.trim());
                continue;
            }
            // A cue number on its own line.
            if line.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
        }
        // Teams VTT: <v Priya Sharma>text</v>
        if let Some(rest) = line.strip_prefix("<v ") {
            if let Some((name, said)) = rest.split_once('>') {
                let said = strip_tags(said);
                push(&mut out, cue_time.take(), Some(name.trim().to_string()), &said);
                continue;
            }
        }
        let line = strip_tags(line);
        let (time, rest) = leading_time(&line);
        // "Priya Sharma  0:01" or "Priya Sharma 00:01:02": a heading for the lines below.
        if let Some((name, t)) = heading(&line) {
            cue_speaker = Some(name);
            cue_time = Some(t);
            continue;
        }
        let (speaker, said) = match speaker_prefix(rest) {
            Some((name, said)) => (Some(name), said.to_string()),
            None => (cue_speaker.clone(), rest.to_string()),
        };
        if said.trim().is_empty() {
            // "Priya:" alone on a line names the lines that follow.
            if speaker.is_some() {
                cue_speaker = speaker;
            }
            if time.is_some() {
                cue_time = time;
            }
            continue;
        }
        let start = time.or(cue_time.take());
        // Subtitles split one sentence over several cues and lines: join a
        // line with no time of its own to the one before it.
        if start.is_none() && speaker.is_none() || (start.is_none() && subtitles) {
            if let Some(last) = out.last_mut() {
                if last.speaker == speaker {
                    last.text.push(' ');
                    last.text.push_str(said.trim());
                    continue;
                }
            }
        }
        push(&mut out, start, speaker, &said);
    }
    out
}

fn push(out: &mut Vec<Line>, start_ms: Option<i64>, speaker: Option<String>, text: &str) {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if !text.is_empty() {
        out.push(Line { start_ms, speaker, text });
    }
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth = 0;
    for c in s.chars() {
        match c {
            '<' => depth += 1,
            '>' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.trim().to_string()
}

/// "1:02", "01:02:03", "00:01:02.500", "00:01:02,500" → ms.
fn clock(s: &str) -> Option<i64> {
    let s = s.trim().trim_matches(|c| c == '[' || c == ']' || c == '(' || c == ')');
    let (main, frac) = match s.split_once(['.', ',']) {
        Some((m, f)) if f.chars().all(|c| c.is_ascii_digit()) && !f.is_empty() => (m, f),
        _ => (s, ""),
    };
    let parts: Vec<&str> = main.split(':').collect();
    if !(2..=3).contains(&parts.len()) || parts.iter().any(|p| p.is_empty() || p.len() > 2 || !p.chars().all(|c| c.is_ascii_digit())) {
        return None;
    }
    let n: Vec<i64> = parts.iter().map(|p| p.parse().unwrap_or(0)).collect();
    let secs = if n.len() == 3 { n[0] * 3600 + n[1] * 60 + n[2] } else { n[0] * 60 + n[1] };
    let ms = if frac.is_empty() { 0 } else { format!("{:0<3}", &frac[..frac.len().min(3)]).parse().unwrap_or(0) };
    Some(secs * 1000 + ms)
}

/// A time at the start of a line: "[00:01:02] …", "00:01:02 …", "(1:02) …".
fn leading_time(line: &str) -> (Option<i64>, &str) {
    let first = line.split_whitespace().next().unwrap_or("");
    match clock(first) {
        Some(t) => (Some(t), line[first.len()..].trim_start().trim_start_matches(['-', '–', '|']).trim_start()),
        None => (None, line),
    }
}

/// "Priya: hello" → ("Priya", "hello"). Names are short and look like names.
fn speaker_prefix(line: &str) -> Option<(String, &str)> {
    let (name, said) = line.split_once(':')?;
    let name = name.trim().trim_matches(|c| c == '[' || c == ']' || c == '*');
    plausible_name(name).then(|| (name.to_string(), said.trim()))
}

/// "Priya Sharma  0:01" → a speaker heading with its time (Otter, Meet).
fn heading(line: &str) -> Option<(String, i64)> {
    let last = line.split_whitespace().last()?;
    let t = clock(last)?;
    let name = line[..line.len() - last.len()].trim();
    plausible_name(name).then(|| (name.to_string(), t))
}

fn plausible_name(name: &str) -> bool {
    let words = name.split_whitespace().count();
    !name.is_empty()
        && name.chars().count() <= 40
        && (1..=4).contains(&words)
        && name.chars().any(|c| c.is_alphabetic())
        && !name.contains("://")
        && !name.chars().any(|c| matches!(c, '?' | '!' | ',' | ';' | '"'))
        // Names are capitalised ("Priya Sharma", "Speaker 2", "Dr. Lee"); sentences are not.
        && name.split_whitespace().all(|w| w.chars().next().is_some_and(|c| c.is_uppercase() || c.is_ascii_digit()))
}

/// Segments and speakers ready for `replace_transcript`, plus the names in
/// order of first appearance (speaker N is `names[N-1]`) and the length.
pub fn to_transcript(lines: &[Line]) -> (Vec<NewSpeaker>, Vec<NewSegment>, Vec<String>, i64) {
    let mut names: Vec<String> = Vec::new();
    let mut segments = Vec::with_capacity(lines.len());
    let mut clock_ms = 0i64;
    for (i, l) in lines.iter().enumerate() {
        let words = l.text.split_whitespace().count().max(1) as i64;
        let start = l.start_ms.unwrap_or(clock_ms);
        let next = lines[i + 1..].iter().find_map(|n| n.start_ms).filter(|n| *n > start);
        let end = next.map(|n| n.min(start + words * MS_PER_WORD * 2)).unwrap_or(start + words * MS_PER_WORD);
        clock_ms = end.max(start + 1);
        let speaker = l.speaker.as_ref().map(|n| {
            let key = match names.iter().position(|x| x.eq_ignore_ascii_case(n)) {
                Some(k) => k,
                None => {
                    names.push(n.clone());
                    names.len() - 1
                }
            };
            format!("import-{key}")
        });
        segments.push(NewSegment {
            channel: "combined".into(),
            start_ms: start,
            end_ms: end.max(start + 1),
            language: None,
            text: l.text.clone(),
            confidence: None,
            speaker,
            overlap: false,
        });
    }
    let speakers = (0..names.len()).map(|k| NewSpeaker { key: format!("import-{k}"), channel: "combined".into(), voice: None }).collect();
    (speakers, segments, names, clock_ms)
}

/// Creates a meeting from a transcript and queues its summary. Returns the meeting id.
pub fn import(app: &AppHandle, title: &str, text: &str) -> AppResult<String> {
    if text.len() > MAX_BYTES {
        return Err(AppError::msg("This transcript is too large to import (over 4 MB of text)."));
    }
    let lines = parse(text);
    if lines.is_empty() {
        return Err(AppError::msg("No transcript text found. Paste the words that were said, or choose a .txt, .vtt or .srt file."));
    }
    let (speakers, segments, names, duration) = to_transcript(&lines);
    let title = if title.trim().is_empty() { "Imported transcript" } else { title.trim() };
    let state = app.state::<AppState>();
    let db = state.db()?;
    let meeting = db.create_meeting(title, SOURCE_IMPORT, "processing")?;
    db.replace_transcript(&meeting.id, &speakers, &segments, "import")?;
    // Speaker N is the Nth name to appear, as in the text: names from the
    // transcript itself, not guesses.
    let mut saved = db.speakers(&meeting.id)?;
    saved.sort_by_key(|s| s.position);
    for (s, name) in saved.iter().zip(&names) {
        db.rename_speaker(&s.id, name)?;
    }
    db.finish_meeting(&meeting.id, "completed", duration)?;
    db.log_privacy_event(
        "transcript_imported",
        Some(&meeting.id),
        Some(&format!("{} lines, {} speakers named in the text", segments.len(), names.len())),
    )?;
    drop(db);
    crate::knowledge::touch(app, &meeting.id);
    // Asked for by importing: queue the summary even when automatic summaries are off.
    if let Err(e) = crate::intelligence::enqueue(app, &meeting.id, Default::default()) {
        tracing::info!(error = %e, "imported transcript waits for a summary");
    }
    let _ = app.emit(crate::recording::EVENT_MEETINGS_CHANGED, ());
    Ok(meeting.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(lines: &[Line]) -> Vec<(Option<i64>, Option<&str>, &str)> {
        lines.iter().map(|l| (l.start_ms, l.speaker.as_deref(), l.text.as_str())).collect()
    }

    #[test]
    fn plain_name_lines() {
        let l = parse("Priya: Let's start.\nTom: Sounds good.\nThe budget is fine.\n\nPriya: Great");
        assert_eq!(
            said(&l),
            vec![(None, Some("Priya"), "Let's start."), (None, Some("Tom"), "Sounds good."), (None, None, "The budget is fine."), (None, Some("Priya"), "Great")]
        );
    }

    #[test]
    fn timestamped_lines_and_headings() {
        let zoom = parse("[00:00:05] Priya Sharma: Hello all\n00:01:10 Tom: Hi");
        assert_eq!(said(&zoom), vec![(Some(5000), Some("Priya Sharma"), "Hello all"), (Some(70_000), Some("Tom"), "Hi")]);
        let otter = parse("Priya Sharma  0:01\nHello all, welcome.\n\nTom Lee  0:09\nThanks. Quick update first.");
        assert_eq!(
            said(&otter),
            vec![(Some(1000), Some("Priya Sharma"), "Hello all, welcome."), (Some(9000), Some("Tom Lee"), "Thanks. Quick update first.")]
        );
    }

    #[test]
    fn subtitles() {
        let vtt = "WEBVTT\n\n1\n00:00:01.000 --> 00:00:03.500\n<v Priya Sharma>Morning everyone.</v>\n\n2\n00:00:04.000 --> 00:00:06.000\n<v Tom>Morning.</v>\n";
        assert_eq!(said(&parse(vtt)), vec![(Some(1000), Some("Priya Sharma"), "Morning everyone."), (Some(4000), Some("Tom"), "Morning.")]);
        let srt = "1\n00:00:01,000 --> 00:00:02,000\nWe should ship\non Friday.\n\n2\n00:00:02,500 --> 00:00:04,000\nAgreed.";
        assert_eq!(said(&parse(srt)), vec![(Some(1000), None, "We should ship on Friday."), (Some(2500), None, "Agreed.")]);
    }

    #[test]
    fn sentences_with_colons_are_not_names() {
        let l = parse("The plan is simple: ship it. Then rest.\nNote this, please: done");
        assert!(l.iter().all(|l| l.speaker.is_none()), "{l:?}");
    }

    #[test]
    fn times_are_estimated_in_order_and_names_numbered_by_appearance() {
        let (speakers, segs, names, duration) = to_transcript(&parse("Tom: one two three\nPriya: four\nTom: five"));
        assert_eq!(names, ["Tom", "Priya"]);
        assert_eq!(speakers.len(), 2);
        assert_eq!(segs[0].speaker.as_deref(), Some("import-0"));
        assert_eq!(segs[2].speaker.as_deref(), Some("import-0"));
        assert!(segs.windows(2).all(|w| w[0].start_ms < w[1].start_ms));
        assert!(duration >= segs[2].end_ms);
    }
}
