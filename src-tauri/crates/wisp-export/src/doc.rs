//! A small document model shared by the Markdown, TXT, PDF and DOCX writers,
//! and the builders that turn a meeting into one.

use crate::model::{clock, duration_label, MeetingExport, Options};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Doc {
    pub title: String,
    pub subtitle: String,
    pub sections: Vec<Section>,
    /// Shown at the foot of every page / end of the file.
    pub footer: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Section {
    pub heading: Option<String>,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Block {
    Para { text: String },
    /// Smaller, grey text: provenance and caveats.
    Note { text: String },
    Bullets { items: Vec<String> },
    Table { header: Vec<String>, rows: Vec<Vec<String>>, widths: Vec<f32> },
    Lines { lines: Vec<DocLine> },
}

#[derive(Debug, Clone, Serialize)]
pub struct DocLine {
    pub time: Option<String>,
    pub speaker: Option<String>,
    pub text: String,
}

const FOOTER: &str = "Made on this computer by Wisp. AI items are suggestions; check them against the transcript.";

/// The footer, with who recorded the meeting when their profile has a name.
fn footer(m: &MeetingExport, base: &str) -> String {
    match m.recorded_by.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
        Some(r) => format!("Recorded by {r}. {base}"),
        None => base.to_string(),
    }
}

fn section(heading: &str, blocks: Vec<Block>) -> Section {
    Section { heading: Some(heading.into()), blocks }
}

fn subtitle(m: &MeetingExport) -> String {
    let mut parts = vec![m.date_label.clone()];
    if m.duration_ms > 0 {
        parts.push(duration_label(m.duration_ms));
    }
    let people = m.speakers();
    if !people.is_empty() {
        parts.push(people.join(", "));
    }
    parts.join(" · ")
}

fn with_times(m: &MeetingExport, text: &str, ids: &[String]) -> String {
    let t = m.times(ids);
    if t.is_empty() {
        text.to_string()
    } else {
        format!("{text} ({})", t.join(", "))
    }
}

fn due_label(due: &Option<String>) -> String {
    match due.as_deref() {
        None | Some("") => "Not said".into(),
        Some(d) if is_iso_date(d) => d.into(),
        Some(d) => format!("“{d}” (as said)"),
    }
}

pub fn is_iso_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10 && b[4] == b'-' && b[7] == b'-' && s.chars().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

/// The text of a line in the chosen language: the translation when asked
/// for and available, else the original (never left blank).
pub fn line_text<'a>(l: &'a crate::model::Line, opts: &Options) -> &'a str {
    if opts.translated {
        l.translated.as_deref().filter(|t| !t.trim().is_empty()).unwrap_or(&l.text)
    } else {
        &l.text
    }
}

pub fn transcript(m: &MeetingExport, opts: &Options) -> Doc {
    let lines = m
        .lines
        .iter()
        .map(|l| DocLine {
            time: opts.timestamps.then(|| clock(l.start_ms)),
            speaker: if opts.speakers { l.speaker.clone() } else { None },
            text: line_text(l, opts).to_string(),
        })
        .collect();
    let mut blocks = Vec::new();
    if opts.translated {
        let lang = m.translation_language.clone().unwrap_or_else(|| "another language".into());
        let missing = m.lines.iter().filter(|l| l.translated.is_none()).count();
        let mut note = format!("Translated into {lang} on this computer by Wisp AI. The original transcript is the record.");
        if missing > 0 {
            note.push_str(&format!(" {missing} line(s) have no translation and are shown as spoken."));
        }
        blocks.push(Block::Note { text: note });
    }
    if m.lines.is_empty() {
        blocks.push(Block::Para { text: "This meeting has no transcript.".into() });
    } else {
        blocks.push(Block::Lines { lines });
    }
    Doc {
        title: m.title.clone(),
        subtitle: subtitle(m),
        sections: vec![Section { heading: None, blocks }],
        footer: footer(m, "Transcript made on this computer by Wisp."),
    }
}

/// The user's edited summary, if any: its Markdown as sections.
fn edited(m: &MeetingExport) -> Option<&str> {
    m.intel.as_ref().and_then(|i| i.document.as_deref()).filter(|d| !d.trim().is_empty())
}

/// Markdown (headings, paragraphs, lists, quotes) as document sections.
/// The first heading-less part is the "Summary" section.
pub fn markdown_sections(md: &str) -> Vec<Section> {
    let mut out: Vec<Section> = vec![section("Summary", Vec::new())];
    let mut para: Vec<String> = Vec::new();
    let mut bullets: Vec<String> = Vec::new();
    fn flush(out: &mut [Section], para: &mut Vec<String>, bullets: &mut Vec<String>) {
        let last = out.last_mut().expect("never empty");
        if !para.is_empty() {
            last.blocks.push(Block::Para { text: para.join(" ") });
            para.clear();
        }
        if !bullets.is_empty() {
            last.blocks.push(Block::Bullets { items: std::mem::take(bullets) });
        }
    }
    let plain = |s: &str| s.replace("**", "").replace("==", "").replace('`', "");
    for line in md.lines() {
        let t = line.trim();
        if t.is_empty() || t.chars().all(|c| c == '-' || c == '*' || c == '_') && t.len() >= 3 {
            flush(&mut out, &mut para, &mut bullets);
        } else if let Some(h) = t.strip_prefix('#') {
            flush(&mut out, &mut para, &mut bullets);
            out.push(section(h.trim_start_matches('#').trim(), Vec::new()));
        } else if let Some(item) = t
            .strip_prefix("- [ ] ")
            .map(|x| format!("☐ {x}"))
            .or_else(|| t.strip_prefix("- [x] ").map(|x| format!("☑ {x}")))
            .or_else(|| t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")).map(String::from))
            .or_else(|| t.split_once(". ").filter(|(n, _)| n.chars().all(|c| c.is_ascii_digit())).map(|(_, x)| x.to_string()))
        {
            if !para.is_empty() {
                flush(&mut out, &mut para, &mut Vec::new());
            }
            let depth = (line.len() - line.trim_start().len()) / 2;
            bullets.push(format!("{}{}", "    ".repeat(depth), plain(&item)));
        } else {
            if !bullets.is_empty() {
                flush(&mut out, &mut Vec::new(), &mut bullets);
            }
            para.push(plain(t.trim_start_matches('>').trim()));
        }
    }
    flush(&mut out, &mut para, &mut bullets);
    out.retain(|s| !s.blocks.is_empty());
    out
}

fn summary_sections(m: &MeetingExport) -> Vec<Section> {
    if let Some(d) = edited(m) {
        return markdown_sections(d);
    }
    let mut out = Vec::new();
    match &m.intel {
        Some(i) if !i.summary.trim().is_empty() => out.push(section("Summary", vec![Block::Para { text: i.summary.clone() }])),
        _ => out.push(section("Summary", vec![Block::Para { text: "No summary has been made for this meeting.".into() }])),
    }
    out
}

fn decisions_section(m: &MeetingExport) -> Section {
    let items: Vec<String> = m
        .decisions
        .iter()
        .map(|d| {
            let tag = if d.status == "confirmed" { "Agreed" } else { "Proposed, not agreed" };
            with_times(m, &format!("{} — {tag}", d.description), &d.source_segment_ids)
        })
        .collect();
    let blocks = if items.is_empty() {
        vec![Block::Para { text: "No decisions were recorded.".into() }]
    } else {
        vec![Block::Bullets { items }]
    };
    section("Decisions", blocks)
}

fn actions_table(m: &MeetingExport) -> Block {
    Block::Table {
        header: vec!["Action".into(), "Owner".into(), "Due".into(), "Status".into(), "Source".into()],
        rows: m
            .actions
            .iter()
            .map(|a| {
                vec![
                    a.title.clone(),
                    a.owner.clone().unwrap_or_else(|| "Not said".into()),
                    due_label(&a.due),
                    status_label(&a.status),
                    source_label(a, m),
                ]
            })
            .collect(),
        widths: vec![3.2, 1.3, 1.4, 1.0, 1.6],
    }
}

pub fn status_label(s: &str) -> String {
    match s {
        "open" => "Open",
        "in_progress" => "In progress",
        "completed" => "Completed",
        "blocked" => "Blocked",
        "cancelled" => "Cancelled",
        other => other,
    }
    .into()
}

fn source_label(a: &crate::model::Action, m: &MeetingExport) -> String {
    let who = match (a.origin.as_str(), a.confirmed) {
        ("ai", true) => "Wisp AI, confirmed",
        ("ai", false) => "Wisp AI suggestion",
        _ => "Added by you",
    };
    let t = m.times(&a.source_segment_ids);
    if t.is_empty() {
        who.into()
    } else {
        format!("{who} · {}", t.join(", "))
    }
}

fn actions_section(m: &MeetingExport) -> Section {
    if m.actions.is_empty() {
        return section("Action items", vec![Block::Para { text: "No action items.".into() }]);
    }
    let mut blocks = vec![actions_table(m)];
    if m.actions.iter().any(|a| a.origin == "ai" && !a.confirmed) {
        blocks.push(Block::Note { text: "Wisp AI suggestions are not confirmed yet. Owners and deadlines appear only when someone said them.".into() });
    }
    section("Action items", blocks)
}

fn notes_list(m: &MeetingExport, heading: &str, items: &[crate::model::Note]) -> Option<Section> {
    (!items.is_empty()).then(|| {
        section(heading, vec![Block::Bullets { items: items.iter().map(|n| with_times(m, &n.description, &n.source_segment_ids)).collect() }])
    })
}

pub fn summary(m: &MeetingExport) -> Doc {
    let mut sections = summary_sections(m);
    if edited(m).is_some() {
        // The edited version already has the decisions and notes as written.
        sections.push(actions_section(m));
        return Doc { title: m.title.clone(), subtitle: subtitle(m), sections, footer: footer(m, FOOTER) };
    }
    if let Some(i) = &m.intel {
        if !i.topics.is_empty() {
            sections.push(section(
                "Topics",
                vec![Block::Bullets {
                    items: i.topics.iter().map(|t| with_times(m, &format!("{} — {}", t.title, t.description), &t.source_segment_ids)).collect(),
                }],
            ));
        }
    }
    sections.push(decisions_section(m));
    sections.push(actions_section(m));
    if let Some(i) = &m.intel {
        sections.extend(notes_list(m, "Blockers", &i.blockers));
        sections.extend(notes_list(m, "Open questions", &i.open_questions));
        sections.extend(notes_list(m, "Follow-ups", &i.follow_ups));
    }
    Doc { title: m.title.clone(), subtitle: subtitle(m), sections, footer: footer(m, FOOTER) }
}

/// Formal minutes: who, what was decided, who does what, what is open.
pub fn minutes(m: &MeetingExport) -> Doc {
    let mut details = vec![format!("Date: {}", m.date_label)];
    if m.duration_ms > 0 {
        details.push(format!("Duration: {}", duration_label(m.duration_ms)));
    }
    let people = m.speakers();
    details.push(format!(
        "Speakers: {}",
        if people.is_empty() { "not labelled".to_string() } else { people.join(", ") }
    ));
    let mut sections = vec![section("Meeting details", vec![Block::Bullets { items: details }])];
    sections.extend(summary_sections(m));
    if edited(m).is_some() {
        sections.push(actions_section(m));
        return Doc { title: format!("Minutes — {}", m.title), subtitle: m.date_label.clone(), sections, footer: footer(m, FOOTER) };
    }
    sections.push(decisions_section(m));
    sections.push(actions_section(m));
    if let Some(i) = &m.intel {
        sections.extend(notes_list(m, "Open questions", &i.open_questions));
        sections.extend(notes_list(m, "Follow-ups", &i.follow_ups));
    }
    Doc { title: format!("Minutes — {}", m.title), subtitle: m.date_label.clone(), sections, footer: footer(m, FOOTER) }
}

pub fn decisions(m: &MeetingExport) -> Doc {
    Doc { title: format!("Decisions — {}", m.title), subtitle: subtitle(m), sections: vec![decisions_section(m)], footer: footer(m, FOOTER) }
}

pub fn actions(m: &MeetingExport) -> Doc {
    Doc { title: format!("Action items — {}", m.title), subtitle: subtitle(m), sections: vec![actions_section(m)], footer: footer(m, FOOTER) }
}

pub fn open_questions(m: &MeetingExport) -> Doc {
    let items = m.intel.as_ref().map(|i| i.open_questions.clone()).unwrap_or_default();
    let s = notes_list(m, "Open questions", &items)
        .unwrap_or_else(|| section("Open questions", vec![Block::Para { text: "No open questions were recorded.".into() }]));
    Doc { title: format!("Open questions — {}", m.title), subtitle: subtitle(m), sections: vec![s], footer: footer(m, FOOTER) }
}

// ---- plain renderers ----------------------------------------------------------

fn md_escape_cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

pub fn to_markdown(d: &Doc) -> String {
    let mut out = format!("# {}\n\n", d.title);
    if !d.subtitle.is_empty() {
        out.push_str(&format!("_{}_\n\n", d.subtitle));
    }
    for s in &d.sections {
        if let Some(h) = &s.heading {
            out.push_str(&format!("## {h}\n\n"));
        }
        for b in &s.blocks {
            match b {
                Block::Para { text } => out.push_str(&format!("{text}\n\n")),
                Block::Note { text } => out.push_str(&format!("> {text}\n\n")),
                Block::Bullets { items } => {
                    for i in items {
                        out.push_str(&format!("- {i}\n"));
                    }
                    out.push('\n');
                }
                Block::Table { header, rows, .. } => {
                    out.push_str(&format!("| {} |\n", header.iter().map(|h| md_escape_cell(h)).collect::<Vec<_>>().join(" | ")));
                    out.push_str(&format!("|{}\n", "---|".repeat(header.len())));
                    for r in rows {
                        out.push_str(&format!("| {} |\n", r.iter().map(|c| md_escape_cell(c)).collect::<Vec<_>>().join(" | ")));
                    }
                    out.push('\n');
                }
                Block::Lines { lines } => {
                    for l in lines {
                        let mut row = String::new();
                        if let Some(t) = &l.time {
                            row.push_str(&format!("`{t}` "));
                        }
                        if let Some(s) = &l.speaker {
                            row.push_str(&format!("**{s}:** "));
                        }
                        row.push_str(&l.text);
                        out.push_str(&row);
                        out.push_str("  \n");
                    }
                    out.push('\n');
                }
            }
        }
    }
    out.push_str(&format!("---\n_{}_\n", d.footer));
    out
}

pub fn to_text(d: &Doc) -> String {
    let mut out = format!("{}\n", d.title);
    if !d.subtitle.is_empty() {
        out.push_str(&format!("{}\n", d.subtitle));
    }
    out.push('\n');
    for s in &d.sections {
        if let Some(h) = &s.heading {
            out.push_str(&format!("{}\n{}\n", h.to_uppercase(), "-".repeat(h.chars().count())));
        }
        for b in &s.blocks {
            match b {
                Block::Para { text } | Block::Note { text } => out.push_str(&format!("{text}\n\n")),
                Block::Bullets { items } => {
                    for i in items {
                        out.push_str(&format!("• {i}\n"));
                    }
                    out.push('\n');
                }
                Block::Table { header, rows, .. } => {
                    for r in rows {
                        let pairs: Vec<String> = header.iter().zip(r).skip(1).map(|(h, c)| format!("{h}: {c}")).collect();
                        out.push_str(&format!("• {} — {}\n", r.first().map(String::as_str).unwrap_or(""), pairs.join("; ")));
                    }
                    out.push('\n');
                }
                Block::Lines { lines } => {
                    for l in lines {
                        let mut row = String::new();
                        if let Some(t) = &l.time {
                            row.push_str(&format!("[{t}] "));
                        }
                        if let Some(s) = &l.speaker {
                            row.push_str(&format!("{s}: "));
                        }
                        row.push_str(&l.text);
                        out.push_str(&row);
                        out.push('\n');
                    }
                    out.push('\n');
                }
            }
        }
    }
    out.push_str(&format!("— {}\n", d.footer));
    out
}
