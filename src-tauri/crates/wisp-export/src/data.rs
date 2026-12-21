//! Structured formats: subtitles, JSON, CSV and XLSX.

use crate::doc::{is_iso_date, line_text, status_label};
use crate::model::{clock, MeetingExport, Options};
use crate::{ExportError, Result};
use serde_json::json;

fn stamp(ms: i64, sep: char) -> String {
    let ms = ms.max(0);
    format!("{:02}:{:02}:{:02}{sep}{:03}", ms / 3_600_000, (ms / 60_000) % 60, (ms / 1000) % 60, ms % 1000)
}

fn cue_text(m: &MeetingExport, i: usize, opts: &Options) -> String {
    let l = &m.lines[i];
    let text = line_text(l, opts);
    match (&l.speaker, opts.speakers) {
        (Some(s), true) => format!("{s}: {text}"),
        _ => text.to_string(),
    }
}

/// A cue never ends before it starts; zero-length lines get one second.
fn cue_end(start: i64, end: i64) -> i64 {
    if end > start { end } else { start + 1000 }
}

pub fn srt(m: &MeetingExport, opts: &Options) -> String {
    let mut out = String::new();
    for (i, l) in m.lines.iter().enumerate() {
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            i + 1,
            stamp(l.start_ms, ','),
            stamp(cue_end(l.start_ms, l.end_ms), ','),
            cue_text(m, i, opts)
        ));
    }
    out
}

pub fn vtt(m: &MeetingExport, opts: &Options) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for (i, l) in m.lines.iter().enumerate() {
        // "-->" inside a cue would end it early.
        let text = cue_text(m, i, opts).replace("-->", "->");
        out.push_str(&format!("{} --> {}\n{}\n\n", stamp(l.start_ms, '.'), stamp(cue_end(l.start_ms, l.end_ms), '.'), text));
    }
    out
}

/// Speaker transcript with original and translated text side by side.
pub fn transcript_json(m: &MeetingExport, opts: &Options) -> Result<Vec<u8>> {
    let lines: Vec<_> = m
        .lines
        .iter()
        .map(|l| {
            json!({
                "id": l.id,
                "start_ms": l.start_ms,
                "end_ms": l.end_ms,
                "time": clock(l.start_ms),
                "speaker": if opts.speakers { l.speaker.clone() } else { None },
                "channel": l.channel,
                "language": l.language,
                "text": l.text,
                "translated_text": l.translated,
                "edited": l.edited,
                "overlap": l.overlap,
                "confidence": l.confidence,
            })
        })
        .collect();
    let v = json!({
        "schema": "wisp.transcript/1",
        "meeting": { "id": m.id, "title": m.title, "started_at": m.started_at, "duration_ms": m.duration_ms },
        "translation_language": m.translation_language,
        "speakers": m.speakers(),
        "lines": lines,
    });
    Ok(serde_json::to_vec_pretty(&v)?)
}

fn action_rows(m: &MeetingExport) -> Vec<[String; 8]> {
    m.actions
        .iter()
        .map(|a| {
            let (due_date, due_said) = match a.due.as_deref() {
                Some(d) if is_iso_date(d) => (d.to_string(), String::new()),
                Some(d) => (String::new(), d.to_string()),
                None => (String::new(), String::new()),
            };
            [
                a.title.clone(),
                a.owner.clone().unwrap_or_default(),
                due_date,
                due_said,
                status_label(&a.status),
                if a.origin == "ai" { "Wisp AI".into() } else { "You".into() },
                if a.confirmed { "Yes".into() } else { "No".into() },
                m.times(&a.source_segment_ids).join(", "),
            ]
        })
        .collect()
}

const ACTION_HEADER: [&str; 8] = ["Action", "Owner", "Due date", "Deadline as said", "Status", "Added by", "Confirmed", "Said at"];

pub fn actions_csv(m: &MeetingExport) -> Result<Vec<u8>> {
    // A UTF-8 BOM makes Excel read Tamil, Hindi and accents correctly.
    let mut w = csv::Writer::from_writer(b"\xEF\xBB\xBF".to_vec());
    w.write_record(ACTION_HEADER)?;
    for r in action_rows(m) {
        // Cells starting with = + - @ would run as formulas in spreadsheets.
        w.write_record(r.iter().map(|c| defuse_formula(c)))?;
    }
    w.into_inner().map_err(|e| ExportError::Other(e.to_string()))
}

pub fn defuse_formula(c: &str) -> String {
    if c.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{c}")
    } else {
        c.to_string()
    }
}

pub fn actions_json(m: &MeetingExport) -> Result<Vec<u8>> {
    let items: Vec<_> = m
        .actions
        .iter()
        .map(|a| {
            json!({
                "title": a.title, "owner": a.owner, "due": a.due, "status": a.status,
                "origin": a.origin, "confirmed": a.confirmed,
                "source_segment_ids": a.source_segment_ids, "said_at": m.times(&a.source_segment_ids),
            })
        })
        .collect();
    Ok(serde_json::to_vec_pretty(&json!({ "schema": "wisp.actions/1", "meeting_id": m.id, "title": m.title, "action_items": items }))?)
}

pub fn actions_xlsx(m: &MeetingExport) -> Result<Vec<u8>> {
    use rust_xlsxwriter::{Format, Workbook};
    let mut wb = Workbook::new();
    let bold = Format::new().set_bold();
    let ws = wb.add_worksheet();
    ws.set_name("Action items")?;
    for (c, h) in ACTION_HEADER.iter().enumerate() {
        ws.write_string_with_format(0, c as u16, *h, &bold)?;
    }
    let rows = action_rows(m);
    for (r, row) in rows.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            // write_string never treats text as a formula.
            ws.write_string(r as u32 + 1, c as u16, cell)?;
        }
    }
    for (c, w) in [44.0, 18.0, 12.0, 18.0, 12.0, 10.0, 10.0, 14.0].iter().enumerate() {
        ws.set_column_width(c as u16, *w)?;
    }
    ws.set_freeze_panes(1, 0)?;
    if !rows.is_empty() {
        ws.autofilter(0, 0, rows.len() as u32, ACTION_HEADER.len() as u16 - 1)?;
    }

    let ds = wb.add_worksheet();
    ds.set_name("Decisions")?;
    for (c, h) in ["Decision", "Status", "Said at"].iter().enumerate() {
        ds.write_string_with_format(0, c as u16, *h, &bold)?;
    }
    for (r, d) in m.decisions.iter().enumerate() {
        ds.write_string(r as u32 + 1, 0, &d.description)?;
        ds.write_string(r as u32 + 1, 1, if d.status == "confirmed" { "Agreed" } else { "Proposed" })?;
        ds.write_string(r as u32 + 1, 2, m.times(&d.source_segment_ids).join(", "))?;
    }
    ds.set_column_width(0, 70.0)?;
    ds.set_column_width(2, 14.0)?;
    Ok(wb.save_to_buffer()?)
}

/// Everything about the meeting except audio, for archives and other tools.
pub fn metadata_json(m: &MeetingExport, manifest: &serde_json::Value) -> Result<Vec<u8>> {
    let v = json!({
        "schema": "wisp.meeting/1",
        "exported_by": format!("Wisp {}", m.app_version),
        "meeting": {
            "id": m.id, "title": m.title, "started_at": m.started_at, "duration_ms": m.duration_ms,
            "speakers": m.speakers(), "translation_language": m.translation_language,
        },
        "summary": m.intel.as_ref().map(|i| json!({
            "schema_version": i.schema_version, "summary": i.summary, "topics": i.topics,
            "blockers": i.blockers, "open_questions": i.open_questions, "follow_ups": i.follow_ups, "edited_document": i.document,
        })),
        "decisions": m.decisions,
        "action_items": m.actions,
        "recordings": m.recordings.iter().map(|r| json!({ "channel": r.channel, "retained": r.retained })).collect::<Vec<_>>(),
        "contents": manifest,
    });
    Ok(serde_json::to_vec_pretty(&v)?)
}
