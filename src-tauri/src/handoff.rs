//! Manual handoff (PRD §27): copy a meeting's summary prompt to use in any AI
//! tool the user trusts, then paste the JSON answer back. Wisp never sends
//! anything itself here; the pasted answer goes through the same parsing and
//! evidence checks as Wisp AI's own, and is saved the same way.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use wisp_llm::harness::{self, Backend, Generated, Options, Output};

use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Plays a fixed answer back to the harness (or captures its prompts).
struct Replay {
    answer: String,
    prompts: Vec<(String, String)>,
}

impl Backend for Replay {
    fn count_tokens(&mut self, texts: &[String]) -> Result<Vec<u32>, String> {
        Ok(texts.iter().map(|t| wisp_cloud::backend::estimate_tokens(t)).collect())
    }
    fn generate(&mut self, system: &str, user: &str, _: &Output, _: u32, _: f32, _: u32, _: &mut dyn FnMut(u32, u32)) -> Result<Generated, String> {
        self.prompts.push((system.to_string(), user.to_string()));
        Ok(Generated { text: self.answer.clone(), finished: true })
    }
}

const EMPTY_DRAFT: &str = r#"{"title":"","summary":"","topics":[],"decisions":[],"action_items":[],"blockers":[],"open_questions":[],"follow_ups":[]}"#;

fn options(template: Option<String>, language: Option<String>) -> Options {
    Options {
        template: template.filter(|t| wisp_llm::prompts::is_template(t)).unwrap_or_else(|| "general".into()),
        custom_focus: None,
        // Your role and team stay on this computer.
        reader: None,
        language: language.filter(|l| l != "auto"),
        ctx_size: crate::cloud::CLOUD_CTX,
        max_output_tokens: 4_000,
        provider: "manual".into(),
        model_id: "manual".into(),
        // The invite stays on this computer too.
        background: None,
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HandoffPrompt {
    pub text: String,
    pub tokens: u32,
}

/// The prompt to copy: Wisp's instructions, the transcript and the answer format.
pub fn prompt(app: &AppHandle, meeting_id: &str, template: Option<String>, language: Option<String>) -> AppResult<HandoffPrompt> {
    let state = app.state::<AppState>();
    let (input, _) = crate::intelligence::input(&state, meeting_id)?;
    if input.lines.is_empty() {
        return Err(AppError::msg("This meeting has no transcript yet. Transcribe it first."));
    }
    let mut replay = Replay { answer: EMPTY_DRAFT.into(), prompts: Vec::new() };
    let _ = harness::summarize(&mut replay, &input, &options(template, language), &mut |_, _| {});
    if replay.prompts.len() != 1 {
        return Err(AppError::msg("This meeting is too long to hand off in one piece. Use Wisp AI or a connected provider instead."));
    }
    let (system, user) = replay.prompts.remove(0);
    let text = format!(
        "{system}\n\n{user}\n\nReply with only one JSON object that matches this JSON Schema, and nothing else:\n{}",
        wisp_llm::intel::DRAFT_SCHEMA.replace('\n', "")
    );
    let tokens = wisp_cloud::backend::estimate_tokens(&text);
    state.db()?.log_privacy_event(
        "handoff_copied",
        Some(meeting_id),
        Some("Summary prompt with the transcript text prepared for you to copy to another AI tool (Wisp sent nothing)"),
    )?;
    Ok(HandoffPrompt { text, tokens })
}

/// Parses an answer from outside Wisp and runs the same evidence checks as
/// for Wisp AI (items must cite real lines; owners and dates must be in them).
pub(crate) fn checked(
    state: &AppState,
    meeting_id: &str,
    template: Option<String>,
    language: Option<String>,
    answer: &str,
    provider: &str,
) -> AppResult<(wisp_llm::intel::MeetingIntel, String)> {
    if wisp_llm::intel::parse_draft(answer).is_none() {
        return Err(AppError::msg("Wisp couldn't read that answer. Paste the whole JSON object the AI tool replied with."));
    }
    let (input, old_title) = crate::intelligence::input(state, meeting_id)?;
    if input.lines.is_empty() {
        return Err(AppError::msg("This meeting has no transcript yet."));
    }
    let mut replay = Replay { answer: answer.to_string(), prompts: Vec::new() };
    let mut opts = options(template, language);
    opts.provider = provider.into();
    opts.model_id = provider.into();
    let intel = harness::summarize(&mut replay, &input, &opts, &mut |_, _| {})
        .map_err(|e| AppError::msg(format!("That answer didn't pass Wisp's checks: {e}")))?;
    if replay.prompts.len() != 1 {
        return Err(AppError::msg("This meeting is too long to summarize from outside Wisp in one piece."));
    }
    Ok((intel, old_title))
}

/// Checks a pasted answer and saves it as the meeting's AI summary.
pub fn import(app: &AppHandle, meeting_id: &str, template: Option<String>, language: Option<String>, answer: &str) -> AppResult<usize> {
    if answer.trim().is_empty() {
        return Err(AppError::msg("Paste the AI tool's answer first"));
    }
    if answer.len() > 2_000_000 {
        return Err(AppError::msg("That answer is too long"));
    }
    let state = app.state::<AppState>();
    let (intel, old_title) = checked(&state, meeting_id, template, language, answer, "manual")?;
    let saved = {
        let mut db = state.db()?;
        let saved = crate::intelligence::save(&mut db, meeting_id, &old_title, &intel, "manual", "manual")?;
        db.log_privacy_event(
            "handoff_imported",
            Some(meeting_id),
            Some(&format!(
                "Summary pasted from another AI tool and checked against the transcript: {} action item(s) added to the to-do list, {} decision(s)",
                saved.added_actions,
                intel.decisions.len()
            )),
        )?;
        saved
    };
    let _ = app.emit(crate::recording::EVENT_MEETINGS_CHANGED, ());
    crate::translation::after_summary(app, meeting_id);
    crate::memory::after_summary(app, meeting_id);
    crate::knowledge::touch(app, meeting_id);
    Ok(saved.added_actions)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wisp_llm::harness::{MeetingInput, TranscriptLine};

    fn input() -> MeetingInput {
        MeetingInput {
            meeting_id: "m".into(),
            title: "Budget".into(),
            lines: vec![
                TranscriptLine { id: "a".into(), start_ms: 0, speaker: "Priya".into(), text: "We agreed to ship the beta on Friday.".into() },
                TranscriptLine { id: "b".into(), start_ms: 5000, speaker: "Ravi".into(), text: "I will send the release notes.".into() },
            ],
            speakers: vec!["Priya".into(), "Ravi".into()],
        }
    }

    #[test]
    fn pasted_answers_get_the_same_checks() {
        let answer = r#"Sure! {"title":"Beta","summary":"Beta ships Friday.","topics":[],
          "decisions":[{"description":"Ship the beta on Friday","status":"agreed","refs":["S1"]}],
          "action_items":[{"title":"Send the release notes","owner":"Ravi","due":null,"refs":["S2"]},
                          {"title":"Invented task","owner":"Bob","due":"tomorrow","refs":["S9"]}],
          "blockers":[],"open_questions":[],"follow_ups":[]}"#;
        let mut replay = Replay { answer: answer.into(), prompts: Vec::new() };
        let intel = harness::summarize(&mut replay, &input(), &options(None, None), &mut |_, _| {}).unwrap();
        assert_eq!(intel.decisions.len(), 1);
        assert_eq!(intel.action_items.len(), 1, "an item citing a line that doesn't exist is dropped");
        assert_eq!(intel.action_items[0].owner.as_deref(), Some("Ravi"));
        assert_eq!(intel.model_metadata.provider, "manual");
    }

    #[test]
    fn the_prompt_is_one_piece_with_the_transcript() {
        let mut replay = Replay { answer: EMPTY_DRAFT.into(), prompts: Vec::new() };
        let _ = harness::summarize(&mut replay, &input(), &options(None, None), &mut |_, _| {});
        assert_eq!(replay.prompts.len(), 1);
        assert!(replay.prompts[0].1.contains("ship the beta on Friday"));
    }
}
