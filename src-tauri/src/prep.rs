//! Meeting preparation (FR-18): a brief about a person, project or topic (or
//! the next meeting in a series) built from the user's own meetings, with no
//! calendar. The sections (previous summaries, what is still open, decisions,
//! what Wisp remembers) are read straight from the database, so they are
//! grounded by construction; Wisp AI's overview on top cites them like an
//! Ask AI answer and says so when they don't support one.

use std::collections::HashMap;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use wisp_storage::{similar_titles, ActionItem, MeetingQuery, MemoryEntry, SearchQuery};

use crate::error::{AppError, AppResult};
use crate::knowledge::AskSource;
use crate::memory::DecisionRef;
use crate::state::AppState;

/// Previous meetings a brief reads at most.
const MAX_MEETINGS: usize = 5;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PrepRequest {
    /// A person, project or topic. Empty with `meeting_id`: that meeting's title.
    pub subject: String,
    /// Prepare for the next meeting like this one.
    pub meeting_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepMeeting {
    pub id: String,
    pub title: String,
    pub started_at: String,
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepNote {
    pub meeting_id: String,
    pub meeting_title: String,
    pub started_at: String,
    /// question, blocker or followup.
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepOverview {
    pub found: bool,
    pub text: String,
    pub sources: Vec<AskSource>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepBrief {
    pub subject: String,
    /// Newest first.
    pub meetings: Vec<PrepMeeting>,
    /// Still open: confirmed and suggested actions of those meetings, and
    /// any open action the subject owns.
    pub actions: Vec<ActionItem>,
    pub notes: Vec<PrepNote>,
    pub decisions: Vec<DecisionRef>,
    pub memory: Vec<MemoryEntry>,
    pub overview: Option<PrepOverview>,
    /// Why there is no overview, when there isn't one.
    pub overview_note: Option<String>,
    pub millis: u64,
}

fn date(iso: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(iso).map(|d| d.with_timezone(&chrono::Local).format("%-d %b %Y").to_string()).unwrap_or_default()
}

fn is_open(a: &ActionItem) -> bool {
    !matches!(a.status.as_str(), "completed" | "cancelled")
}

fn action_text(a: &ActionItem) -> String {
    let mut t = format!(
        "Action item: {} · owner: {} · due: {} · status: {}",
        a.title,
        a.owner.as_deref().filter(|o| !o.trim().is_empty()).unwrap_or("not given"),
        a.due_date.as_deref().unwrap_or("not given"),
        a.status
    );
    if !a.confirmed {
        t.push_str(" · suggested by Wisp AI, not confirmed");
    }
    t
}

/// The meetings a brief is about, best first.
fn related(app: &AppHandle, subject: &str, seed: Option<&str>) -> AppResult<Vec<String>> {
    let state = app.state::<AppState>();
    let mut score: HashMap<String, f32> = HashMap::new();
    {
        let db = state.db()?;
        if let Some(id) = seed {
            let m = db.get_meeting(id)?;
            *score.entry(m.id.clone()).or_default() += 100.0;
            // The same series: other meetings with nearly the same title.
            for o in db.list_meetings(&MeetingQuery::default())? {
                if o.id != m.id && similar_titles(&o.title, &m.title) {
                    *score.entry(o.id).or_default() += 50.0;
                }
            }
        }
        for id in db.meetings_with_person(subject)? {
            *score.entry(id).or_default() += 20.0;
        }
    }
    let hits = crate::knowledge::search(app, &SearchQuery { text: subject.to_string(), limit: Some(200), ..Default::default() })?;
    for h in hits.hits {
        let w = match (h.kind.as_str(), h.matched.as_str()) {
            ("title", _) => 8.0,
            (_, "meaning") => 0.5,
            _ => 1.0,
        };
        *score.entry(h.meeting_id).or_default() += w;
    }
    let db = state.db()?;
    let mut ids: Vec<(String, f32)> = score
        .into_iter()
        .filter(|(id, _)| db.get_meeting(id).is_ok_and(|m| !m.archived && !matches!(m.status.as_str(), "recording" | "paused")))
        .collect();
    ids.sort_by(|a, b| b.1.total_cmp(&a.1));
    Ok(ids.into_iter().take(MAX_MEETINGS).map(|(id, _)| id).collect())
}

pub fn prepare(app: &AppHandle, req: &PrepRequest) -> AppResult<PrepBrief> {
    let started = Instant::now();
    let state = app.state::<AppState>();
    let mut subject = req.subject.split_whitespace().collect::<Vec<_>>().join(" ");
    if subject.is_empty() {
        if let Some(id) = &req.meeting_id {
            subject = state.db()?.get_meeting(id)?.title;
        }
    }
    if subject.is_empty() {
        return Err(AppError::msg("Type a person, project or topic to prepare for"));
    }
    if subject.chars().count() > 200 {
        return Err(AppError::msg("Keep it under 200 characters"));
    }
    let ids = related(app, &subject, req.meeting_id.as_deref())?;

    let db = state.db()?;
    let mut meetings = Vec::new();
    let mut notes = Vec::new();
    let mut actions: Vec<ActionItem> = Vec::new();
    for id in &ids {
        let m = db.get_meeting(id)?;
        let summary = db.latest_summary(id)?;
        let text = |v: &serde_json::Value, f: &str| v.get(f).and_then(|x| x.as_str()).map(str::trim).filter(|s| !s.is_empty()).map(String::from);
        if let Some(s) = &summary {
            for (field, kind) in [("open_questions", "question"), ("blockers", "blocker"), ("follow_ups", "followup")] {
                for n in s.payload.get(field).and_then(|x| x.as_array()).cloned().unwrap_or_default() {
                    if let Some(t) = text(&n, "description") {
                        notes.push(PrepNote { meeting_id: m.id.clone(), meeting_title: m.title.clone(), started_at: m.started_at.clone(), kind: kind.into(), text: t });
                    }
                }
            }
        }
        actions.extend(db.list_actions(Some(id))?.into_iter().filter(is_open));
        meetings.push(PrepMeeting { id: m.id, title: m.title, started_at: m.started_at, summary: summary.and_then(|s| text(&s.payload, "summary")) });
    }
    // Anything still open that the subject owns, from any meeting.
    let owner = subject.to_lowercase();
    for a in db.list_actions(None)?.into_iter().filter(|a| is_open(a) && a.owner.as_deref().is_some_and(|o| o.trim().to_lowercase() == owner)) {
        if !actions.iter().any(|x| x.id == a.id) {
            actions.push(a);
        }
    }
    actions.truncate(25);
    let decisions: Vec<DecisionRef> = db
        .recent_decisions(Some(&ids), 25)?
        .into_iter()
        .map(|(d, title, started_at)| DecisionRef { id: d.id, meeting_id: d.meeting_id, meeting_title: title, started_at, description: d.description, status: d.status })
        .collect();
    let memory = db.memory_about(&subject)?;
    meetings.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    drop(db);

    let (overview, overview_note) = if meetings.is_empty() && memory.is_empty() {
        (None, Some(format!("Nothing in your meetings mentions “{subject}” yet.")))
    } else {
        match overview(app, &subject, &meetings, &actions, &notes, &decisions, &memory) {
            Ok(o) => (Some(o), None),
            Err(e) => (None, Some(e.to_string())),
        }
    };
    if let Ok(db) = state.db() {
        let _ = db.log_privacy_event(
            "brief_prepared_locally",
            req.meeting_id.as_deref(),
            Some(&format!("Prepared a brief from {} meeting(s) on this computer; nothing left this device", meetings.len())),
        );
    }
    Ok(PrepBrief { subject, meetings, actions, notes, decisions, memory, overview, overview_note, millis: started.elapsed().as_millis() as u64 })
}

/// Wisp AI's short overview, citing the brief's own items.
#[allow(clippy::too_many_arguments)]
fn overview(
    app: &AppHandle,
    subject: &str,
    meetings: &[PrepMeeting],
    actions: &[ActionItem],
    notes: &[PrepNote],
    decisions: &[DecisionRef],
    memory: &[MemoryEntry],
) -> AppResult<PrepOverview> {
    let state = app.state::<AppState>();
    let model = crate::intelligence::active_model(&state)?
        .ok_or_else(|| AppError::msg("Download a Wisp AI model in Settings → AI Models to get a written overview. The sections below come straight from your meetings."))?;
    let plan = crate::intelligence::plan(&state, &model)?;
    let chat = crate::models::store(&state).path(&model);

    // Sources in time order, oldest meeting first, so the latest state reads last.
    let mut items: Vec<(wisp_llm::ask::Source, AskSource)> = Vec::new();
    let mut push = |label: String, text: String, meeting_id: &str, title: &str, started_at: &str, kind: &str, ref_id: &str| {
        let n = items.len() + 1;
        items.push((
            wisp_llm::ask::Source { label, text: text.clone() },
            AskSource { n, meeting_id: meeting_id.into(), meeting_title: title.into(), started_at: started_at.into(), kind: kind.into(), ref_id: ref_id.into(), start_ms: None, text },
        ));
    };
    for m in meetings.iter().rev() {
        let head = format!("{} · {}", m.title, date(&m.started_at));
        if let Some(s) = &m.summary {
            push(format!("{head} · summary"), s.clone(), &m.id, &m.title, &m.started_at, "summary", &m.id);
        }
        for d in decisions.iter().filter(|d| d.meeting_id == m.id) {
            let what = if d.status == "confirmed" { "decision (agreed)" } else { "decision (proposed, not agreed)" };
            push(format!("{head} · {what}"), d.description.clone(), &m.id, &m.title, &m.started_at, "decision", &d.id);
        }
        for n in notes.iter().filter(|n| n.meeting_id == m.id) {
            let what = match n.kind.as_str() {
                "question" => "open question",
                "blocker" => "blocker",
                _ => "follow-up",
            };
            push(format!("{head} · {what}"), n.text.clone(), &m.id, &m.title, &m.started_at, n.kind.as_str(), &m.id);
        }
        // Only confirmed actions: the model tends to state a suggestion as a
        // commitment. Suggestions stay in the "Still open" list, labelled.
        for a in actions.iter().filter(|a| a.confirmed && a.meeting_id.as_deref() == Some(m.id.as_str())) {
            push(format!("{head} · action item"), action_text(a), &m.id, &m.title, &m.started_at, "action", &a.id);
        }
    }
    for a in actions.iter().filter(|a| a.confirmed && !meetings.iter().any(|m| a.meeting_id.as_deref() == Some(m.id.as_str()))) {
        let title = a.meeting_title.clone().unwrap_or_else(|| "No meeting".into());
        push(format!("{title} · action item"), action_text(a), a.meeting_id.as_deref().unwrap_or(""), &title, "", "action", &a.id);
    }
    for e in memory {
        push(format!("Wisp memory, approved by the user · {}", e.kind), format!("{}: {}", e.subject, e.detail), "", "Memory", "", "memory", &e.id);
    }
    if items.is_empty() {
        return Err(AppError::msg("These meetings have no summaries yet, so there is nothing to write an overview from."));
    }
    let sources: Vec<wisp_llm::ask::Source> = items.iter().map(|(s, _)| s.clone()).collect();
    let question = format!(
        "Prepare me for my next meeting about “{subject}”. In at most six short bullet points, say where things stand, \
what was decided, and what is still open or owed and by whom. Cite every point."
    );
    let today = chrono::Local::now().format("%A %-d %B %Y").to_string();
    let ctx = plan.settings.ctx_size;
    let (answer, _) = crate::knowledge::with_engine(app, Some((chat, plan.settings)), |p| wisp_llm::ask::ask(p, &question, &sources, &today, ctx))?;
    let cited = answer.sources.iter().filter_map(|n| items.get(n - 1).map(|(_, a)| a.clone())).collect();
    Ok(PrepOverview { found: answer.found, text: answer.text, sources: cited })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_text_says_what_is_unknown_and_unconfirmed() {
        let a = ActionItem {
            id: "a".into(),
            meeting_id: None,
            meeting_title: None,
            title: "Send screenshots".into(),
            owner: None,
            due_date: Some("2027-01-04".into()),
            status: "open".into(),
            origin: "ai".into(),
            confirmed: false,
            source_segment_ids: vec![],
            created_at: String::new(),
            updated_at: String::new(),
        };
        let t = action_text(&a);
        assert!(t.contains("owner: not given") && t.contains("due: 2027-01-04") && t.ends_with("not confirmed"));
        assert!(is_open(&a));
    }
}
