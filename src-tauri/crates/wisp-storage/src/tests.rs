use super::*;

fn db() -> Db {
    Db::open_in_memory().unwrap()
}

const KEY: [u8; 32] = [7; 32];

#[test]
fn plaintext_database_is_encrypted_in_place_with_search_intact() {
    use crate::encryption::{encrypt_in_place, file_state, FileState};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wisp.db");
    let id = {
        // A database as Wisp 0.6 left it: plaintext, WAL, with keyword and
        // vector indexes.
        semantic::register_vec();
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        // Close without folding the WAL back in, as after a crash: the writes
        // stay in wisp.db-wal. (Leaking the connection instead would keep the
        // file open, and Windows refuses to rename an open file.)
        conn.set_db_config(rusqlite::config::DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true).unwrap();
        let d = Db::init(conn).unwrap();
        let m = d.create_meeting("Budget review", "manual", "completed").unwrap();
        d.replace_transcript(&m.id, &[], &[seg(0, "the marketing budget doubles")], "t").unwrap();
        let p = Passage { kind: "line".into(), ref_id: "x".into(), start_ms: Some(0), end_ms: Some(1), text: "budget".into() };
        d.save_index(&m.id, "m1", "s", &[(p, unit(0, 0.0))]).unwrap();
        drop(d);
        m.id
    };
    let wal = dir.path().join("wisp.db-wal");
    assert!(std::fs::metadata(&wal).map(|m| m.len() > 0).unwrap_or(false), "the writes are still in the WAL");
    assert_eq!(file_state(&path).unwrap(), FileState::Plain);
    assert!(encrypt_in_place(&path, &KEY).unwrap());
    assert_eq!(file_state(&path).unwrap(), FileState::Encrypted);
    assert!(!encrypt_in_place(&path, &KEY).unwrap(), "second run does nothing");
    let raw = std::fs::read(&path).unwrap();
    assert!(!raw.windows(9).any(|w| w == b"marketing"), "plaintext left in the file");
    assert!(!dir.path().join("wisp.db.encrypting").exists());

    assert!(matches!(Db::open(&path, &[8; 32]), Err(StorageError::WrongKey)));
    let d = Db::open(&path, &KEY).unwrap();
    assert_eq!(d.schema_version().unwrap(), 18);
    assert_eq!(d.get_meeting(&id).unwrap().title, "Budget review");
    let q = SearchQuery { text: "marketing".into(), ..Default::default() };
    assert_eq!(d.search(&q).unwrap().len(), 1, "keyword index survived");
    let hits = d.semantic_search(&unit(0, 0.0), &SearchQuery::default(), 5).unwrap();
    assert_eq!(hits.len(), 1, "vector index survived");
}

#[test]
fn encrypted_database_needs_its_key() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wisp.db");
    Db::open(&path, &KEY).unwrap().create_meeting("Secret plans", "manual", "completed").unwrap();
    assert_eq!(crate::encryption::file_state(&path).unwrap(), crate::encryption::FileState::Encrypted);
    assert!(matches!(Db::open(&path, &[1; 32]), Err(StorageError::WrongKey)));
    let wal = std::fs::read(dir.path().join("wisp.db-wal")).unwrap_or_default();
    let main = std::fs::read(&path).unwrap();
    for bytes in [wal, main] {
        assert!(!bytes.windows(6).any(|w| w == b"Secret"));
    }
}

#[test]
fn database_copies_to_another_key_while_open() {
    use crate::encryption::copy_database;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wisp.db");
    let live = Db::open(&path, &KEY).unwrap();
    let m = live.create_meeting("Quarterly plan", "manual", "completed").unwrap();
    live.replace_transcript(&m.id, &[], &[seg(0, "the marketing budget doubles")], "t").unwrap();
    live.create_meeting("Standup", "manual", "completed").unwrap();

    // Backup: same key, while the app still has it open.
    let backup = dir.path().join("backup.db");
    let info = copy_database(&path, &KEY, &backup, &KEY).unwrap();
    assert_eq!(info.meetings, 2);
    assert_eq!(info.schema_version, 18);

    // Restore on another computer: its own key.
    let other = [9u8; 32];
    let restored = dir.path().join("restored.db");
    copy_database(&backup, &KEY, &restored, &other).unwrap();
    assert!(matches!(Db::open(&restored, &KEY), Err(StorageError::WrongKey)));
    let d = Db::open(&restored, &other).unwrap();
    assert_eq!(d.get_meeting(&m.id).unwrap().title, "Quarterly plan");
    let q = SearchQuery { text: "marketing".into(), ..Default::default() };
    assert_eq!(d.search(&q).unwrap().len(), 1, "keyword index came along");

    // The wrong key leaves nothing behind.
    let bad = dir.path().join("bad.db");
    assert!(copy_database(&backup, &[1; 32], &bad, &other).is_err());
    assert!(!bad.exists());
}

#[test]
fn migrates_to_latest() {
    assert_eq!(db().schema_version().unwrap(), 18);
}

#[test]
fn reopening_file_db_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wisp.db");
    let id = {
        let d = Db::open(&path, &KEY).unwrap();
        d.create_meeting("Standup", "manual", "completed").unwrap().id
    };
    let d = Db::open(&path, &KEY).unwrap();
    assert_eq!(d.schema_version().unwrap(), 18);
    assert_eq!(d.get_meeting(&id).unwrap().title, "Standup");
}

#[test]
fn meeting_lifecycle_and_listing() {
    let d = db();
    let a = d.create_meeting("Design review", "manual", "recording").unwrap();
    let b = d.create_meeting("1:1 with Priya", "manual", "completed").unwrap();
    assert_eq!(a.status, "recording");

    let done = d.finish_meeting(&a.id, "completed", 61_000).unwrap();
    assert_eq!(done.duration_ms, 61_000);
    assert!(done.ended_at.is_some());

    d.update_meeting(&b.id, &MeetingPatch { archived: Some(true), ..Default::default() }).unwrap();
    let visible = d.list_meetings(&MeetingQuery::default()).unwrap();
    assert_eq!(visible.len(), 1);
    let all = d
        .list_meetings(&MeetingQuery { include_archived: true, ..Default::default() })
        .unwrap();
    assert_eq!(all.len(), 2);

    d.update_meeting(&a.id, &MeetingPatch { favorite: Some(true), ..Default::default() }).unwrap();
    let favs = d
        .list_meetings(&MeetingQuery { favorites_only: true, ..Default::default() })
        .unwrap();
    assert_eq!(favs.len(), 1);
    assert_eq!(favs[0].id, a.id);
}

#[test]
fn rejects_unknown_status_and_empty_title() {
    let d = db();
    assert!(d.create_meeting("x", "manual", "bogus").is_err());
    let m = d.create_meeting("x", "manual", "completed").unwrap();
    assert!(d
        .update_meeting(&m.id, &MeetingPatch { title: Some("  ".into()), ..Default::default() })
        .is_err());
}

#[test]
fn search_matches_title_and_notes_and_escapes_wildcards() {
    let d = db();
    let a = d.create_meeting("Roadmap sync", "manual", "completed").unwrap();
    let b = d.create_meeting("Customer call", "manual", "completed").unwrap();
    d.save_notes(&b.id, "Discussed the 100% uptime SLA").unwrap();

    let q = |s: &str| {
        d.list_meetings(&MeetingQuery { search: Some(s.into()), ..Default::default() })
            .unwrap()
            .into_iter()
            .map(|m| m.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(q("roadmap"), vec![a.id.clone()]);
    assert_eq!(q("uptime"), vec![b.id.clone()]);
    assert_eq!(q("100%"), vec![b.id.clone()]);
    assert!(q("_").is_empty(), "underscore must be literal, not a wildcard");
}

#[test]
fn deleting_meeting_cascades_and_returns_audio_paths() {
    let d = db();
    let m = d.create_meeting("Call", "manual", "completed").unwrap();
    d.add_recording(&NewRecording {
        meeting_id: m.id.clone(),
        channel: "microphone".into(),
        path: "/tmp/a.wav".into(),
        format: "wav".into(),
        sample_rate: 48_000,
        channels: 1,
        device_name: None,
    })
    .unwrap();
    d.save_notes(&m.id, "hello").unwrap();
    d.create_action(&NewAction { meeting_id: Some(m.id.clone()), title: "Follow up".into(), ..Default::default() })
        .unwrap();

    let paths = d.delete_meeting(&m.id).unwrap();
    assert_eq!(paths, vec!["/tmp/a.wav".to_string()]);
    assert!(d.list_actions(None).unwrap().is_empty());
    assert!(d.recordings_for(&m.id).unwrap().is_empty());
    assert_eq!(d.get_notes(&m.id).unwrap().body_md, "");
    assert!(d.delete_meeting(&m.id).is_err());
}

#[test]
fn actions_crud_and_null_owner_deadline() {
    let d = db();
    let m = d.create_meeting("Planning", "manual", "completed").unwrap();
    let a = d
        .create_action(&NewAction {
            meeting_id: Some(m.id.clone()),
            title: " Benchmark local models ".into(),
            owner: Some("  ".into()),
            due_date: None,
        })
        .unwrap();
    assert_eq!(a.title, "Benchmark local models");
    assert_eq!(a.owner, None, "blank owner must stay null, never invented");
    assert_eq!(a.meeting_title.as_deref(), Some("Planning"));
    assert_eq!(d.get_meeting(&m.id).unwrap().open_actions, 1);

    let a = d
        .update_action(
            &a.id,
            &ActionPatch { owner: Some(Some("Arun".into())), due_date: Some(Some("2027-01-10".into())), ..Default::default() },
        )
        .unwrap();
    assert_eq!(a.owner.as_deref(), Some("Arun"));

    let a = d
        .update_action(&a.id, &ActionPatch { status: Some("completed".into()), owner: Some(None), ..Default::default() })
        .unwrap();
    assert_eq!(a.status, "completed");
    assert_eq!(a.owner, None);
    assert_eq!(a.due_date.as_deref(), Some("2027-01-10"), "absent field is left unchanged");
    assert_eq!(d.get_meeting(&m.id).unwrap().open_actions, 0);

    assert!(d.update_action(&a.id, &ActionPatch { status: Some("done".into()), ..Default::default() }).is_err());

    let standalone = d.create_action(&NewAction { title: "Personal todo".into(), ..Default::default() }).unwrap();
    assert_eq!(standalone.meeting_id, None);
    assert_eq!(d.list_actions(None).unwrap().len(), 2);
    assert_eq!(d.list_actions(Some(&m.id)).unwrap().len(), 1);

    d.delete_action(&standalone.id).unwrap();
    assert_eq!(d.list_actions(None).unwrap().len(), 1);
}

#[test]
fn action_patch_json_distinguishes_absent_from_null() {
    let p: ActionPatch = serde_json::from_str(r#"{"owner": null}"#).unwrap();
    assert_eq!(p.owner, Some(None));
    assert_eq!(p.due_date, None);
}

#[test]
fn settings_roundtrip_and_interrupted_meetings() {
    let d = db();
    d.set_setting("recording.mode", &serde_json::json!("ask")).unwrap();
    d.set_setting("recording.mode", &serde_json::json!("manual")).unwrap();
    assert_eq!(d.get_setting("recording.mode").unwrap(), Some(serde_json::json!("manual")));
    assert_eq!(d.all_settings().unwrap().len(), 1);

    let m = d.create_meeting("Crashed", "manual", "recording").unwrap();
    d.create_meeting("Fine", "manual", "completed").unwrap();
    let stuck = d.interrupted_meetings().unwrap();
    assert_eq!(stuck.len(), 1);
    assert_eq!(stuck[0].id, m.id);
    d.log_privacy_event("recording_recovered", Some(&m.id), None).unwrap();
}

#[test]
fn retention_finds_old_retained_recordings_only() {
    let d = db();
    let m = d.create_meeting("Old call", "manual", "completed").unwrap();
    let r = d
        .add_recording(&NewRecording {
            meeting_id: m.id.clone(),
            channel: "microphone".into(),
            path: "/tmp/old.wav".into(),
            format: "wav".into(),
            sample_rate: 48_000,
            channels: 1,
            device_name: None,
        })
        .unwrap();
    assert!(d.expired_recordings("2000-01-01T00:00:00Z").unwrap().is_empty());
    let future = "2999-01-01T00:00:00Z";
    assert_eq!(d.expired_recordings(future).unwrap().len(), 1);
    d.mark_audio_deleted(&r.id).unwrap();
    assert!(d.expired_recordings(future).unwrap().is_empty());
    let kept = &d.recordings_for(&m.id).unwrap()[0];
    assert!(!kept.retained);
}

fn seg(start: i64, text: &str) -> NewSegment {
    NewSegment {
        channel: "microphone".into(),
        start_ms: start,
        end_ms: start + 1000,
        language: Some("en".into()),
        text: text.into(),
        confidence: Some(0.9),
        speaker: None,
        overlap: false,
    }
}

#[test]
fn transcript_replace_is_atomic_and_ordered() {
    let d = db();
    let m = d.create_meeting("Call", "manual", "completed").unwrap();
    d.save_notes(&m.id, "my notes").unwrap();
    d.replace_transcript(&m.id, &[], &[seg(2000, "second"), seg(0, "first")], "base@abc").unwrap();
    let t = d.transcript(&m.id).unwrap();
    assert_eq!(t.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), vec!["first", "second"]);
    assert_eq!(t[0].model_revision.as_deref(), Some("base@abc"));

    d.replace_transcript(&m.id, &[], &[seg(0, "redo")], "small@def").unwrap();
    let t = d.transcript(&m.id).unwrap();
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].text, "redo");
    assert_eq!(d.get_notes(&m.id).unwrap().body_md, "my notes", "re-transcribing never touches notes");

    d.delete_meeting(&m.id).unwrap();
    assert!(d.transcript(&m.id).unwrap().is_empty());
}

#[test]
fn jobs_queue_claim_and_recover() {
    let d = db();
    let a = d.create_meeting("A", "manual", "completed").unwrap();
    let b = d.create_meeting("B", "manual", "completed").unwrap();
    let ja = d.enqueue_job(&a.id, "transcribe", false).unwrap();
    assert_eq!(d.enqueue_job(&a.id, "transcribe", false).unwrap().id, ja.id, "no duplicate queued job");
    d.enqueue_job(&b.id, "transcribe", false).unwrap();

    let first = d.claim_next_job("transcribe").unwrap().unwrap();
    assert_eq!(first.meeting_id, a.id);
    assert_eq!(first.status, "running");
    assert_eq!(first.attempts, 1);

    // crash: running job goes back to the queue
    assert_eq!(d.requeue_running_jobs().unwrap(), 1);
    let again = d.claim_next_job("transcribe").unwrap().unwrap();
    assert_eq!(again.id, ja.id);
    assert_eq!(again.attempts, 2);
    d.set_job_status(&again.id, "failed", Some("no model")).unwrap();
    let latest = d.latest_job(&a.id, "transcribe").unwrap().unwrap();
    assert_eq!(latest.error.as_deref(), Some("no model"));
    assert!(d.set_job_status(&again.id, "bogus", None).is_err());

    // a finished job does not block a new request
    let retry = d.enqueue_job(&a.id, "transcribe", false).unwrap();
    assert_ne!(retry.id, ja.id);
    assert_eq!(d.claim_next_job("transcribe").unwrap().unwrap().meeting_id, b.id);
}

#[test]
fn speakers_are_numbered_by_first_appearance_and_editable() {
    let d = db();
    let m = d.create_meeting("Group call", "manual", "completed").unwrap();
    let sp = |k: &str, ch: &str| NewSpeaker { key: k.into(), channel: ch.into(), voice: None };
    let with = |start: i64, text: &str, speaker: &str| NewSegment { speaker: Some(speaker.into()), ..seg(start, text) };
    d.replace_transcript(
        &m.id,
        &[sp("sys-0", "system"), sp("mic-0", "microphone"), sp("unused", "system")],
        &[with(5000, "hello from the call", "sys-0"), with(0, "hi all", "mic-0"), with(9000, "bye", "sys-0")],
        "small@x",
    )
    .unwrap();
    let speakers = d.speakers(&m.id).unwrap();
    assert_eq!(speakers.len(), 2, "speakers without lines are not created");
    assert_eq!((speakers[0].label.as_str(), speakers[0].channel.as_str()), ("Speaker 1", "microphone"));
    assert_eq!((speakers[1].label.as_str(), speakers[1].channel.as_str()), ("Speaker 2", "system"));
    assert!(!d.transcript_has_user_changes(&m.id).unwrap());

    d.rename_speaker(&speakers[1].id, "  Priya ").unwrap();
    assert_eq!(d.speakers(&m.id).unwrap()[1].display_name.as_deref(), Some("Priya"));
    assert!(d.transcript_has_user_changes(&m.id).unwrap());
    d.rename_speaker(&speakers[1].id, "").unwrap();
    assert_eq!(d.speakers(&m.id).unwrap()[1].display_name, None);

    let t = d.transcript(&m.id).unwrap();
    let edited = d.update_segment_text(&t[0].id, "Hi all!").unwrap();
    assert!(edited.edited && edited.text == "Hi all!");
    assert!(d.update_segment_text(&t[0].id, "  ").is_err());

    d.set_segment_speaker(&t[0].id, Some(&speakers[1].id)).unwrap();
    d.merge_speakers(&speakers[0].id, &speakers[1].id).unwrap();
    assert_eq!(d.speakers(&m.id).unwrap().len(), 1);
    assert!(d.transcript(&m.id).unwrap().iter().all(|s| s.speaker_id.as_deref() == Some(speakers[1].id.as_str())));

    let other = d.create_meeting("Other", "manual", "completed").unwrap();
    d.replace_transcript(&other.id, &[sp("a", "microphone")], &[with(0, "x", "a")], "r").unwrap();
    let foreign = d.speakers(&other.id).unwrap()[0].id.clone();
    assert!(d.set_segment_speaker(&t[0].id, Some(&foreign)).is_err());
    assert!(d.merge_speakers(&foreign, &speakers[1].id).is_err());
}

#[test]
fn live_segments_append_then_get_replaced() {
    let d = db();
    let m = d.create_meeting("Live", "manual", "recording").unwrap();
    d.append_segments(&m.id, &[seg(0, "live one")], "live:small").unwrap();
    d.append_segments(&m.id, &[seg(30000, "live two")], "live:small").unwrap();
    assert_eq!(d.transcript(&m.id).unwrap().len(), 2);
    d.replace_transcript(&m.id, &[], &[seg(0, "final")], "small@x").unwrap();
    let t = d.transcript(&m.id).unwrap();
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].model_revision.as_deref(), Some("small@x"));
}

#[test]
fn v1_database_upgrades_in_place() {
    // A 0.1/0.2 database (schema v1) with data keeps it after upgrading.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wisp.db");
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(include_str!("schema.sql")).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute(
            "INSERT INTO meetings (id, title, status, source, started_at, created_at, updated_at)
             VALUES ('m', 'Old', 'completed', 'manual', '2026-01-01', '2026-01-01', '2026-01-01')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO transcript_segments (id, meeting_id, channel, start_ms, end_ms, text, created_at)
             VALUES ('s', 'm', 'microphone', 0, 1000, 'old line', '2026-01-01')",
            [],
        )
        .unwrap();
    }
    // As at start-up: encrypt the old plaintext file, then migrate.
    assert!(crate::encryption::encrypt_in_place(&path, &KEY).unwrap());
    let d = Db::open(&path, &KEY).unwrap();
    assert_eq!(d.schema_version().unwrap(), 18);
    let t = d.transcript("m").unwrap();
    assert_eq!(t[0].text, "old line");
    assert!(!t[0].edited);
}

#[test]
fn confirming_replacement_is_remembered_on_the_queued_job() {
    let d = db();
    let m = d.create_meeting("M", "manual", "completed").unwrap();
    let j = d.enqueue_job(&m.id, "transcribe", false).unwrap();
    assert!(!j.replace_edits);
    let again = d.enqueue_job(&m.id, "transcribe", true).unwrap();
    assert_eq!(again.id, j.id);
    assert!(again.replace_edits, "the user's confirmation is not lost on a deduplicated job");
    assert!(d.claim_next_job("transcribe").unwrap().unwrap().replace_edits);
}

#[test]
fn merging_speakers_counts_as_a_user_change() {
    let d = db();
    let m = d.create_meeting("M", "manual", "completed").unwrap();
    let sp = |k: &str| NewSpeaker { key: k.into(), channel: "system".into(), voice: None };
    let with = |start: i64, speaker: &str| NewSegment { speaker: Some(speaker.into()), ..seg(start, "x") };
    d.replace_transcript(&m.id, &[sp("a"), sp("b")], &[with(0, "a"), with(1000, "b")], "r").unwrap();
    let s = d.speakers(&m.id).unwrap();
    assert!(!d.transcript_has_user_changes(&m.id).unwrap());
    d.merge_speakers(&s[1].id, &s[0].id).unwrap();
    assert!(d.transcript_has_user_changes(&m.id).unwrap());
}

#[test]
fn ai_action_items_go_straight_to_the_list() {
    let mut d = db();
    let m = d.create_meeting("Meeting — Thu 18 Dec, 10:00", "manual", "completed").unwrap();
    let payload = serde_json::json!({"schema_version": "1.0", "title": "Beta launch"});
    let act = |t: &str| AiAction { title: t.into(), owner: Some("Arun".into()), due_date: None, source_segment_ids: vec!["s1".into()] };
    let dec = AiDecision { description: "Ship on the 15th".into(), status: "confirmed".into(), source_segment_ids: vec!["s2".into()] };
    let r = d
        .save_intelligence(&m.id, &payload, "local", "qwen", "1.0", std::slice::from_ref(&dec), &[act("Fix the Windows crash"), act("Update FAQ")], Some("Beta launch"))
        .unwrap();
    assert_eq!((r.added_actions, r.title_updated), (2, true));
    assert_eq!(d.get_meeting(&m.id).unwrap().title, "Beta launch");
    // Both are to-dos right away, in the global list too.
    assert_eq!(d.list_actions(None).unwrap().len(), 2);
    assert_eq!(d.get_meeting(&m.id).unwrap().open_actions, 2);
    let mine = d.list_actions(Some(&m.id)).unwrap();
    assert!(mine.iter().all(|a| a.confirmed && a.origin == "ai" && a.source_segment_ids == vec!["s1"]));
    // The user removes one and edits the other.
    let faq = mine.iter().find(|a| a.title.contains("FAQ")).unwrap();
    d.delete_action(&faq.id).unwrap();
    let fix = mine.iter().find(|a| a.title.contains("Windows")).unwrap();
    d.update_action(&fix.id, &ActionPatch { title: Some("Fix the Windows crash on start".into()), ..Default::default() }).unwrap();

    // Make it again: the edited to-do stays, its repeat is skipped, the
    // removed one doesn't come back, a new one is added; decisions are replaced.
    let r = d
        .save_intelligence(&m.id, &payload, "local", "qwen", "1.0", &[dec], &[act("Fix Windows crash on start"), act("Update the FAQ"), act("Email legal")], None)
        .unwrap();
    assert_eq!((r.added_actions, r.skipped_duplicates, r.title_updated), (1, 2, false));
    let titles: Vec<String> = d.list_actions(Some(&m.id)).unwrap().into_iter().map(|a| a.title).collect();
    assert_eq!(titles.len(), 2);
    assert!(titles.contains(&"Fix the Windows crash on start".to_string()) && titles.contains(&"Email legal".to_string()));
    assert_eq!(d.decisions(&m.id).unwrap().len(), 1);
    assert_eq!(d.latest_summary(&m.id).unwrap().unwrap().payload["title"], "Beta launch");
    let dec_id = d.decisions(&m.id).unwrap()[0].id.clone();
    d.set_decision_status(&dec_id, "suggested").unwrap();
    assert!(d.set_decision_status(&dec_id, "maybe").is_err());
}

#[test]
fn job_options_are_stored_and_refreshed_while_queued() {
    let d = db();
    let m = d.create_meeting("M", "manual", "completed").unwrap();
    let j = d.enqueue_job_with(&m.id, "summarize", false, Some(r#"{"template":"standup"}"#)).unwrap();
    assert_eq!(j.options, r#"{"template":"standup"}"#);
    let j2 = d.enqueue_job_with(&m.id, "summarize", false, Some(r#"{"template":"sales"}"#)).unwrap();
    assert_eq!(j2.id, j.id);
    assert_eq!(j2.options, r#"{"template":"sales"}"#);
    assert_eq!(d.enqueue_job(&m.id, "transcribe", false).unwrap().options, "{}");
}

#[test]
fn translations_follow_their_lines() {
    let d = db();
    let m = d.create_meeting("Call", "manual", "completed").unwrap();
    let other = d.create_meeting("Other", "manual", "completed").unwrap();
    d.replace_transcript(&m.id, &[], &[seg(0, "hello"), seg(1000, "bye")], "r").unwrap();
    d.replace_transcript(&other.id, &[], &[seg(0, "x")], "r").unwrap();
    let t = d.transcript(&m.id).unwrap();
    let foreign = d.transcript(&other.id).unwrap()[0].id.clone();
    assert_eq!(d.translation_language(&m.id).unwrap(), None);

    let n = d
        .save_translations(&m.id, "Tamil", &[(t[0].id.clone(), "வணக்கம்".into()), (t[1].id.clone(), "  ".into()), (foreign.clone(), "no".into())])
        .unwrap();
    assert_eq!(n, 1, "blank text and other meetings' lines are ignored");
    assert_eq!(d.translation_language(&m.id).unwrap().as_deref(), Some("Tamil"));
    assert_eq!(d.transcript(&m.id).unwrap()[0].translated_text.as_deref(), Some("வணக்கம்"));
    assert_eq!(d.transcript(&other.id).unwrap()[0].translated_text, None);

    // Editing a line drops its now-stale translation.
    d.update_segment_text(&t[0].id, "hello there").unwrap();
    assert_eq!(d.transcript(&m.id).unwrap()[0].translated_text, None);

    // A new language replaces the old one entirely.
    d.save_translations(&m.id, "Tamil", &[(t[0].id.clone(), "வணக்கம்".into())]).unwrap();
    d.save_translations(&m.id, "Hindi", &[(t[1].id.clone(), "अलविदा".into())]).unwrap();
    let tr = d.transcript(&m.id).unwrap();
    assert_eq!((tr[0].translated_text.as_deref(), tr[1].translated_text.as_deref()), (None, Some("अलविदा")));

    // Re-transcribing clears it; so does clearing.
    d.replace_transcript(&m.id, &[], &[seg(0, "redo")], "r2").unwrap();
    assert_eq!(d.translation_language(&m.id).unwrap(), None);
    d.save_translations(&m.id, "Hindi", &[]).unwrap();
    d.clear_translation(&m.id).unwrap();
    assert_eq!(d.translation_language(&m.id).unwrap(), None);
}

#[test]
fn every_meeting_source_is_accepted_by_the_schema() {
    let d = db();
    for src in MEETING_SOURCES {
        assert_eq!(d.create_meeting("x", src, "recording").unwrap().source, src);
    }
    assert!(d.create_meeting("x", "detected", "recording").is_err());
}

#[test]
fn intel_translations_follow_their_source_text() {
    let mut d = db();
    let m = d.create_meeting("Sync", "manual", "completed").unwrap();
    d.replace_transcript(&m.id, &[], &[seg(0, "We ship on Friday")], "test").unwrap();
    let payload = serde_json::json!({"schema_version": "1.0", "summary": "Ship Friday.", "topics": [{"title": "Launch", "description": "Beta", "source_segment_ids": []}],
        "blockers": [], "open_questions": [{"description": "Who tests?", "source_segment_ids": []}], "follow_ups": []});
    let actions = vec![AiAction { title: "Write FAQ".into(), ..Default::default() }];
    d.save_intelligence(&m.id, &payload, "local", "x", "1", &[], &actions, None).unwrap();
    let src: std::collections::HashMap<_, _> = d.intel_sources(&m.id).unwrap().into_iter().collect();
    assert_eq!(src["summary"], "Ship Friday.");
    assert_eq!(src["topic.0.title"], "Launch");
    assert_eq!(src["question.0"], "Who tests?");
    let action_key = src.keys().find(|k| k.starts_with("action.")).unwrap().clone();

    // The transcript decides the language.
    assert!(d.save_intel_translations(&m.id, "Tamil", &[("summary".into(), "Ship Friday.".into(), "x".into())]).is_err());
    let line = d.transcript(&m.id).unwrap()[0].id.clone();
    d.save_translations(&m.id, "Tamil", &[(line, "வெள்ளி".into())]).unwrap();
    let n = d
        .save_intel_translations(
            &m.id,
            "Tamil",
            &[
                ("summary".into(), "Ship Friday.".into(), "வெள்ளிக்கிழமை".into()),
                (action_key.clone(), "Write FAQ".into(), "FAQ எழுது".into()),
                ("question.0".into(), "stale source".into(), "ignored".into()),
            ],
        )
        .unwrap();
    assert_eq!(n, 2);
    assert_eq!(d.intel_translations(&m.id).unwrap().len(), 2);

    // Editing the action makes its translation stale.
    let id = action_key.trim_start_matches("action.").to_string();
    d.update_action(&id, &ActionPatch { title: Some("Write the FAQ".into()), ..Default::default() }).unwrap();
    let t = d.intel_translations(&m.id).unwrap();
    assert!(!t.contains_key(&action_key));
    assert_eq!(t["summary"], "வெள்ளிக்கிழமை");

    // Removing the translation removes all of it.
    d.clear_translation(&m.id).unwrap();
    assert!(d.intel_translations(&m.id).unwrap().is_empty());
}

#[test]
fn keyword_search_covers_every_text_and_follows_deletes() {
    let mut d = db();
    let m = d.create_meeting("Beta launch review", "manual", "completed").unwrap();
    d.replace_transcript(&m.id, &[], &[seg(0, "We ship the beta on Friday"), seg(5000, "இன்று கொஞ்சம் போங்கும்"), seg(9000, "AI is on track")], "t").unwrap();
    d.save_notes(&m.id, "Remember the onboarding checklist").unwrap();
    let payload = serde_json::json!({"schema_version": "1.0", "summary": "Old summary about pricing", "topics": []});
    d.save_intelligence(&m.id, &payload, "local", "x", "1", &[], &[], None).unwrap();
    let payload = serde_json::json!({"schema_version": "1.0", "summary": "The team agreed the beta date", "topics": [{"title": "Launch", "description": "Beta timing", "source_segment_ids": []}]});
    d.save_intelligence(&m.id, &payload, "local", "x", "1", &[AiDecision { description: "Beta ships Friday".into(), status: "confirmed".into(), source_segment_ids: vec![] }], &[AiAction { title: "Write FAQ".into(), owner: Some("Meena".into()), ..Default::default() }], None).unwrap();
    let other = d.create_meeting("Hiring sync", "manual", "completed").unwrap();
    d.replace_transcript(&other.id, &[], &[seg(0, "Friday interviews")], "t").unwrap();

    let q = |t: &str| SearchQuery { text: t.into(), ..Default::default() };
    let kinds = |t: &str| {
        let mut k: Vec<String> = d.search(&q(t)).unwrap().into_iter().map(|h| h.kind).collect();
        k.sort();
        k
    };
    // Every word must match; case is ignored.
    assert_eq!(kinds("BETA friday"), vec!["decision", "line"]);
    assert_eq!(d.search(&q("friday")).unwrap().len(), 3);
    // Line hits carry their time; title, notes, owner and topics are searchable.
    let hit = d.search(&q("ship the beta")).unwrap().remove(0);
    assert_eq!((hit.kind.as_str(), hit.start_ms), ("line", Some(0)));
    assert_eq!(kinds("launch review"), vec!["title"]);
    assert_eq!(kinds("checklist"), vec!["notes"]);
    assert_eq!(kinds("meena"), vec!["action"]);
    assert_eq!(kinds("beta timing"), vec!["summary"]);
    // Only the newest summary counts.
    assert!(kinds("pricing").is_empty());
    // Tamil text and short words.
    assert_eq!(kinds("கொஞ்சம்"), vec!["line"]);
    assert_eq!(kinds("ai track"), vec!["line"]);
    // A quoted phrase stays together.
    assert!(d.search(&q("\"friday we\"")).unwrap().is_empty());
    // Filters.
    let only = SearchQuery { text: "friday".into(), meeting_id: Some(other.id.clone()), ..Default::default() };
    assert_eq!(d.search(&only).unwrap().len(), 1);
    // A translation is found too, and the snippet marks the match.
    let line = d.transcript(&m.id).unwrap()[1].id.clone();
    d.save_translations(&m.id, "English", &[(line, "today it goes a little".into())]).unwrap();
    let hit = d.search(&q("\"goes a little\"")).unwrap().remove(0);
    assert_eq!(hit.kind, "line");
    let [a, b] = hit.highlights[0];
    let units: Vec<u16> = hit.snippet.encode_utf16().collect();
    assert_eq!(String::from_utf16(&units[a..b]).unwrap(), "goes a little");
    // Editing a line re-indexes it; deleting the meeting removes everything.
    d.update_segment_text(&d.transcript(&m.id).unwrap()[0].id, "We ship the gamma on Friday").unwrap();
    assert!(kinds("gamma").contains(&"line".to_string()));
    d.delete_meeting(&m.id).unwrap();
    assert!(d.search(&q("beta")).unwrap().is_empty());
    let left: i64 = d.conn.query_row("SELECT count(*) FROM search_fts WHERE meeting_id = ?1", [&m.id], |r| r.get(0)).unwrap();
    assert_eq!(left, 0);
}

/// A unit vector pointing mostly along `axis`.
fn unit(axis: usize, tilt: f32) -> Vec<f32> {
    let mut v = vec![0.0f32; SEARCH_DIMS];
    v[axis] = 1.0;
    v[(axis + 1) % SEARCH_DIMS] = tilt;
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    v.iter().map(|x| x / n).collect()
}

#[test]
fn passages_cover_transcript_summary_decisions_actions_and_notes() {
    let mut d = db();
    let m = d.create_meeting("Planning", "manual", "completed").unwrap();
    let mut lines: Vec<_> = (0..12).map(|i| seg(i * 10_000, &format!("line {i} {}", "word ".repeat(20)))).collect();
    lines[3] = seg(30_000, "We will ship on Friday");
    d.replace_transcript(&m.id, &[], &lines, "t").unwrap();
    d.save_notes(&m.id, "First idea\n\nSecond idea").unwrap();
    let payload = serde_json::json!({"schema_version": "1.0", "summary": "Shipping plan", "topics": [{"title": "Launch", "description": "Dates", "source_segment_ids": []}]});
    d.save_intelligence(&m.id, &payload, "local", "x", "1",
        &[AiDecision { description: "Ship Friday".into(), status: "confirmed".into(), source_segment_ids: vec![] }],
        &[AiAction { title: "Write notes".into(), ..Default::default() }], None).unwrap();
    let p = d.passages(&m.id).unwrap();
    let kinds: Vec<&str> = p.iter().map(|p| p.kind.as_str()).collect();
    assert!(kinds.iter().filter(|k| **k == "line").count() >= 2, "{kinds:?}");
    for k in ["summary", "decision", "action", "notes"] {
        assert!(kinds.contains(&k), "{k} missing: {kinds:?}");
    }
    // Windows keep time and overlap by one line; every line is in one.
    let windows: Vec<&Passage> = p.iter().filter(|p| p.kind == "line").collect();
    assert_eq!(windows[0].start_ms, Some(0));
    for l in d.transcript(&m.id).unwrap() {
        assert!(windows.iter().any(|w| w.text.contains(l.text.trim())), "{} not indexed", l.text);
    }
    let summary = p.iter().find(|p| p.kind == "summary").unwrap();
    assert!(summary.text.contains("Topic: Launch — Dates"));
    let action = p.iter().find(|p| p.kind == "action").unwrap();
    assert!(action.text.contains("owner: not given") && action.text.contains("status: open"), "{}", action.text);
    // The signature changes with the content.
    let before = Db::passages_signature(&p);
    d.save_notes(&m.id, "Changed").unwrap();
    assert_ne!(before, Db::passages_signature(&d.passages(&m.id).unwrap()));
}

#[test]
fn semantic_index_finds_nearest_and_follows_deletes() {
    let d = db();
    let a = d.create_meeting("Budget", "manual", "completed").unwrap();
    let b = d.create_meeting("Hiring", "manual", "completed").unwrap();
    d.replace_transcript(&a.id, &[], &[seg(0, "money")], "t").unwrap();
    d.replace_transcript(&b.id, &[], &[seg(0, "people")], "t").unwrap();
    assert_eq!(d.meetings_to_index("m1").unwrap().len(), 2);
    let p = |t: &str| Passage { kind: "line".into(), ref_id: t.into(), start_ms: Some(0), end_ms: Some(1), text: t.into() };
    d.save_index(&a.id, "m1", "s", &[(p("costs"), unit(0, 0.0)), (p("revenue"), unit(0, 0.6))]).unwrap();
    d.save_index(&b.id, "m1", "s", &[(p("candidates"), unit(5, 0.0))]).unwrap();
    assert!(d.meetings_to_index("m1").unwrap().is_empty());
    assert_eq!(d.meetings_to_index("m2").unwrap().len(), 2, "another model means index again");
    assert_eq!(d.index_state(&a.id).unwrap(), Some(("m1".into(), "s".into())));
    assert_eq!(d.index_stats("m1").unwrap(), (2, 3));

    let q = SearchQuery::default();
    let hits = d.semantic_search(&unit(0, 0.1), &q, 10).unwrap();
    let order: Vec<&str> = hits.iter().map(|h| h.passage.text.as_str()).collect();
    assert_eq!(order, vec!["costs", "revenue", "candidates"]);
    assert!(hits[0].distance < 0.01 && hits[2].distance > 0.9);
    assert_eq!(hits[0].meeting_title, "Budget");
    // One meeting only.
    let only = SearchQuery { meeting_id: Some(b.id.clone()), ..Default::default() };
    let hits = d.semantic_search(&unit(0, 0.1), &only, 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].passage.text, "candidates");
    // A keyword hit maps to its passage.
    let kw = SearchHit { kind: "line".into(), meeting_id: a.id.clone(), meeting_title: String::new(), started_at: String::new(),
        ref_id: "x".into(), start_ms: Some(0), snippet: String::new(), highlights: vec![], matched: "words".into() };
    let found = d.passage_for(&kw).unwrap().unwrap();
    assert!(found.passage.kind == "line" && found.meeting_id == a.id);
    // Stored vectors come back as saved.
    let stored = d.stored_vectors(&a.id).unwrap();
    assert_eq!(stored.get("revenue"), Some(&unit(0, 0.6)));
    // Re-indexing replaces; the wrong size is refused.
    d.save_index(&a.id, "m1", "s2", &[(p("costs only"), unit(0, 0.0))]).unwrap();
    assert_eq!(d.index_stats("m1").unwrap(), (2, 2));
    assert!(d.save_index(&a.id, "m1", "s", &[(p("x"), vec![1.0; 3])]).is_err());
    // Deleting a meeting removes its passages, vectors and state.
    d.delete_meeting(&a.id).unwrap();
    let hits = d.semantic_search(&unit(0, 0.0), &q, 10).unwrap();
    assert_eq!(hits.iter().map(|h| h.passage.text.as_str()).collect::<Vec<_>>(), vec!["candidates"]);
    let vecs: i64 = d.conn.query_row("SELECT count(*) FROM search_vec", [], |r| r.get(0)).unwrap();
    assert_eq!(vecs, 1);
    assert_eq!(d.index_state(&a.id).unwrap(), None);
    d.clear_semantic_index().unwrap();
    let vecs: i64 = d.conn.query_row("SELECT count(*) FROM search_vec", [], |r| r.get(0)).unwrap();
    assert_eq!(vecs, 0);
}

#[test]
fn hybrid_merge_joins_words_and_meaning() {
    let hit = |kind: &str, ref_id: &str, start: Option<i64>| SearchHit {
        kind: kind.into(),
        meeting_id: "m".into(),
        meeting_title: "T".into(),
        started_at: "2026-01-01".into(),
        ref_id: ref_id.into(),
        start_ms: start,
        snippet: "s".into(),
        highlights: vec![],
        matched: "words".into(),
    };
    let ph = |kind: &str, ref_id: &str, span: Option<(i64, i64)>, text: &str, distance: f32| PassageHit {
        id: 1,
        meeting_id: "m".into(),
        meeting_title: "T".into(),
        started_at: "2026-01-01".into(),
        passage: Passage { kind: kind.into(), ref_id: ref_id.into(), start_ms: span.map(|s| s.0), end_ms: span.map(|s| s.1), text: text.into() },
        distance,
    };
    let keyword = vec![hit("title", "m", None), hit("line", "l7", Some(70_000))];
    let semantic = vec![
        ph("line", "l5", Some((50_000, 90_000)), "we talked about the budget", 0.3),
        ph("decision", "d1", None, "Decision: cut costs", 0.4),
        ph("line", "l9", Some((100_000, 120_000)), "unrelated", 0.9),
    ];
    let out = merge_hits(keyword, &semantic, "budget", 10);
    // The line in the window is found by both and ranks first; the far
    // passage is dropped; the decision comes from meaning alone.
    assert_eq!(out.len(), 3);
    assert_eq!((out[0].ref_id.as_str(), out[0].matched.as_str()), ("l7", "both"));
    let d = out.iter().find(|h| h.kind == "decision").unwrap();
    assert_eq!(d.matched, "meaning");
    assert!(out.iter().all(|h| h.ref_id != "l9"));
    // Overlapping windows found by meaning alone are separate "meaning" results.
    let overlapping = vec![
        ph("line", "l6", Some((58_000, 96_000)), "the ads budget", 0.3),
        ph("line", "l1", Some((0, 70_000)), "release build", 0.5),
    ];
    let out = merge_hits(vec![], &overlapping, "advertising spend", 10);
    assert_eq!(out.iter().map(|h| (h.ref_id.as_str(), h.matched.as_str())).collect::<Vec<_>>(), vec![("l6", "meaning"), ("l1", "meaning")]);
    // Meaning-only results still mark the query words they contain.
    let only = merge_hits(vec![], &semantic[..1], "budget", 10);
    assert_eq!(only[0].highlights.len(), 1);
}

#[test]
fn memory_rebuild_keeps_entries_and_sources_and_allows_organisations() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wisp.db");
    let (m, id) = {
        let mut d = Db::open(&path, &KEY).unwrap();
        let m = d.create_meeting("Bank call", "manual", "completed").unwrap();
        let s = MemorySuggestion { kind: "term".into(), subject: "SIB".into(), detail: "The bank we're onboarding.".into(), segment_ids: vec!["seg-1".into()] };
        d.save_memory_suggestions(&m.id, &[s]).unwrap();
        let id = d.list_memory().unwrap()[0].id.clone();
        // Back to v16: v18's columns go too, so both run again.
        d.conn.execute_batch("ALTER TABLE calendar_events DROP COLUMN agenda; ALTER TABLE meetings DROP COLUMN calendar_agenda;").unwrap();
        d.conn.pragma_update(None, "user_version", 16).unwrap();
        (m.id, id)
    };
    // Reopening runs v17 (and v18) again over the data: nothing is lost.
    let d = Db::open(&path, &KEY).unwrap();
    assert_eq!(d.schema_version().unwrap(), 18);
    let e = d.get_memory(&id).unwrap();
    assert_eq!((e.subject.as_str(), e.sources.len()), ("SIB", 1));
    // It can now be an organisation.
    d.update_memory(&id, &MemoryPatch { kind: Some("organization".into()), ..Default::default() }).unwrap();
    assert_eq!(d.get_memory(&id).unwrap().kind, "organization");
    // The source trigger still works: deleting the meeting marks an approved entry.
    d.update_memory(&id, &MemoryPatch { status: Some("active".into()), ..Default::default() }).unwrap();
    d.delete_meeting(&m).unwrap();
    assert!(d.get_memory(&id).unwrap().invalidated);
}

#[test]
fn memory_suggestions_approval_and_source_deletion() {
    let mut d = db();
    let a = d.create_meeting("Launch sync", "manual", "completed").unwrap();
    let b = d.create_meeting("Launch retro", "manual", "completed").unwrap();
    let s = |kind: &str, subject: &str, detail: &str| MemorySuggestion {
        kind: kind.into(),
        subject: subject.into(),
        detail: detail.into(),
        segment_ids: vec!["seg-1".into()],
    };
    let added = d
        .save_memory_suggestions(&a.id, &[s("person", "Priya", "Owns the release build."), s("term", "PAY-482", "The payment SDK ticket."), s("preference", "x", "y"), s("person", " ", "empty")])
        .unwrap();
    assert_eq!(added, 2, "preferences come only from the user; empty subjects are dropped");
    assert_eq!(d.memory_suggestion_count().unwrap(), 2);

    // Running again on the same meeting replaces untouched suggestions.
    assert_eq!(d.save_memory_suggestions(&a.id, &[s("person", "Priya", "Owns the release build.")]).unwrap(), 1);
    let list = d.list_memory().unwrap();
    assert_eq!(list.len(), 1);
    let priya = &list[0];
    assert_eq!((priya.status.as_str(), priya.origin.as_str()), ("suggested", "ai"));
    assert_eq!(priya.sources[0].meeting_title, "Launch sync");

    // Approve; the same fact from another meeting adds a source, not a copy.
    d.update_memory(&priya.id, &MemoryPatch { status: Some("active".into()), ..Default::default() }).unwrap();
    assert_eq!(d.save_memory_suggestions(&b.id, &[s("person", "priya", "Owns the  release build.")]).unwrap(), 0);
    assert_eq!(d.get_memory(&priya.id).unwrap().sources.len(), 2);

    // A dismissed fact is not suggested again.
    let t = d.save_memory_suggestions(&b.id, &[s("person", "priya", "Owns the release build."), s("topic", "Trial length", "14 or 7 days, open.")]).unwrap();
    assert_eq!(t, 1);
    let trial = d.list_memory().unwrap().into_iter().find(|e| e.subject == "Trial length").unwrap();
    d.update_memory(&trial.id, &MemoryPatch { status: Some("dismissed".into()), ..Default::default() }).unwrap();
    assert_eq!(d.save_memory_suggestions(&b.id, &[s("topic", "Trial length", "14 or 7 days, open.")]).unwrap(), 0);
    assert!(d.list_memory().unwrap().iter().all(|e| e.status != "dismissed"));

    // The user's own entry; search by subject or detail.
    let pref = d.create_memory(&NewMemory { kind: "preference".into(), subject: "Briefs".into(), detail: "Keep briefs to five bullets.".into() }).unwrap();
    assert_eq!((pref.status.as_str(), pref.origin.as_str()), ("active", "user"));
    assert!(d.create_memory(&NewMemory { kind: "secret".into(), subject: "x".into(), detail: "y".into() }).is_err());
    assert_eq!(d.memory_about("priya").unwrap().len(), 1);
    assert_eq!(d.memory_about("release").unwrap()[0].subject, "Priya");
    d.update_memory(&priya.id, &MemoryPatch { status: Some("disabled".into()), ..Default::default() }).unwrap();
    assert!(d.memory_about("priya").unwrap().is_empty(), "disabled memory is never used");

    // Deleting a source meeting invalidates what depended on it (FR-17).
    d.delete_meeting(&b.id).unwrap();
    let p = d.get_memory(&priya.id).unwrap();
    assert!(p.invalidated && p.sources.len() == 1);
    assert!(d.get_memory(&trial.id).is_err(), "dismissed AI entry goes with its only source");
    d.update_memory(&priya.id, &MemoryPatch { detail: Some("Release manager.".into()), status: Some("active".into()), ..Default::default() }).unwrap();
    assert!(!d.get_memory(&priya.id).unwrap().invalidated, "editing means the user checked it");
    // Approved entry keeps itself (flagged) when its last source goes.
    d.delete_meeting(&a.id).unwrap();
    let p = d.get_memory(&priya.id).unwrap();
    assert!(p.invalidated && p.sources.is_empty());
    assert!(d.get_memory(&pref.id).is_ok() && !d.get_memory(&pref.id).unwrap().invalidated);
    assert_eq!(d.clear_memory().unwrap(), 2);
}

#[test]
fn people_and_decisions_across_meetings() {
    let mut d = db();
    let m = d.create_meeting("Sync", "manual", "completed").unwrap();
    d.create_action(&NewAction { meeting_id: Some(m.id.clone()), title: "Send screenshots".into(), owner: Some("Arjun".into()), due_date: None }).unwrap();
    assert_eq!(d.meetings_with_person("arjun").unwrap(), vec![m.id.clone()]);
    assert!(d.meetings_with_person("Meena").unwrap().is_empty());
    assert_eq!(d.known_people(10).unwrap(), vec!["Arjun".to_string()]);
    d.save_intelligence(
        &m.id,
        &serde_json::json!({"summary": "s"}),
        "local",
        "m",
        "1",
        &[AiDecision { description: "Ship iOS first".into(), status: "confirmed".into(), source_segment_ids: vec![] }],
        &[],
        None,
    )
    .unwrap();
    let all = d.recent_decisions(None, 10).unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].1, "Sync");
    assert_eq!(d.recent_decisions(Some(std::slice::from_ref(&m.id)), 10).unwrap().len(), 1);
    assert!(d.recent_decisions(Some(&[]), 10).unwrap().is_empty());
}

/// Trial run on a copy of a real database:
/// `WISP_DB_COPY=/path/copy.db cargo test -p wisp-storage -- --ignored real_copy`
#[test]
#[ignore]
fn real_copy_encrypts_and_reads_back() {
    let Ok(p) = std::env::var("WISP_DB_COPY") else { return };
    let path = std::path::PathBuf::from(p);
    let before = {
        let d = Db::init(rusqlite::Connection::open(&path).unwrap()).unwrap();
        (d.list_meetings(&Default::default()).unwrap().len(), d.search(&SearchQuery { text: "the".into(), ..Default::default() }).unwrap().len())
    };
    assert!(crate::encryption::encrypt_in_place(&path, &KEY).unwrap());
    let d = Db::open(&path, &KEY).unwrap();
    let after = (d.list_meetings(&Default::default()).unwrap().len(), d.search(&SearchQuery { text: "the".into(), ..Default::default() }).unwrap().len());
    assert_eq!(before, after);
    let vecs: i64 = d.conn.query_row("SELECT count(*) FROM search_vec", [], |r| r.get(0)).unwrap();
    eprintln!("meetings, keyword hits: {after:?}; vectors: {vecs}");
}

#[test]
fn calendar_events_replace_per_source_and_meetings_keep_attendees() {
    let db = db();
    let ev = |uid: &str, start: &str, end: &str| CalendarEvent {
        id: String::new(),
        source_id: String::new(),
        uid: uid.into(),
        title: format!("Event {uid}"),
        starts_at: start.into(),
        ends_at: end.into(),
        all_day: false,
        location: None,
        join_url: None,
        attendees: r#"[{"name":"Priya","email":"priya@example.com"}]"#.into(),
        calendar: "Work".into(),
        agenda: Some("1. Launch".into()),
    };
    db.replace_calendar_events("a", &[ev("1", "2026-12-18T09:00:00Z", "2026-12-18T10:00:00Z"), ev("2", "2026-12-19T09:00:00Z", "2026-12-19T10:00:00Z")]).unwrap();
    db.replace_calendar_events("b", &[ev("1", "2026-12-18T11:00:00Z", "2026-12-18T12:00:00Z")]).unwrap();
    let day = db.calendar_events_between("2026-12-18T00:00:00Z", "2026-12-19T00:00:00Z").unwrap();
    assert_eq!(day.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["a:1", "b:1"]);
    // A new sync replaces only that source.
    db.replace_calendar_events("a", &[]).unwrap();
    assert_eq!(db.calendar_events_between("2026-12-01T00:00:00Z", "2027-01-01T00:00:00Z").unwrap().len(), 1);
    db.delete_calendar_source("b").unwrap();
    assert!(db.calendar_events_between("2026-12-01T00:00:00Z", "2027-01-01T00:00:00Z").unwrap().is_empty());

    let m = db.create_meeting("Standup", "manual", "recording").unwrap();
    assert_eq!(db.meeting_calendar_attendees(&m.id).unwrap(), "[]");
    db.set_meeting_calendar(&m.id, "Standup", r#"[{"name":"Arun"}]"#, Some("1. Launch")).unwrap();
    assert_eq!(db.meeting_calendar_attendees(&m.id).unwrap(), r#"[{"name":"Arun"}]"#);
    let invite = db.meeting_invite(&m.id).unwrap();
    assert_eq!((invite.event_title.as_deref(), invite.agenda.as_deref()), (Some("Standup"), Some("1. Launch")));
    assert_eq!(day[0].agenda.as_deref(), Some("1. Launch"));
}

#[test]
fn spaces_group_meetings_and_never_lose_them() {
    let d = db();
    let spaces = d.list_spaces().unwrap();
    assert_eq!(spaces.len(), 1);
    assert_eq!(spaces[0].id, MY_SPACE);
    assert_eq!(spaces[0].name, "My Space");

    let a = d.create_meeting("Kickoff", "manual", "completed").unwrap();
    let b = d.create_meeting("Standup", "manual", "completed").unwrap();
    assert_eq!(a.space_id, None, "new meetings start in My Space");

    let client = d.create_space("  Client   A ").unwrap();
    assert_eq!(client.name, "Client A");
    assert!(d.create_space("client a").is_err(), "names are unique, ignoring case");
    assert!(d.create_space("   ").is_err());

    d.move_meetings_to_space(std::slice::from_ref(&a.id), &client.id).unwrap();
    assert_eq!(d.get_meeting(&a.id).unwrap().space_id.as_deref(), Some(client.id.as_str()));
    let counts: Vec<(String, i64)> = d.list_spaces().unwrap().into_iter().map(|s| (s.name, s.meetings)).collect();
    assert_eq!(counts, vec![("My Space".to_string(), 1), ("Client A".to_string(), 1)]);

    d.rename_space(&client.id, "Acme").unwrap();
    assert!(d.move_meetings_to_space(std::slice::from_ref(&b.id), "missing").is_err());

    // Deleting a space keeps its meetings, back in My Space.
    d.delete_space(&client.id).unwrap();
    assert_eq!(d.get_meeting(&a.id).unwrap().space_id, None);
    assert!(d.delete_space(MY_SPACE).is_err());
    assert_eq!(d.valid_space(Some(&client.id)).unwrap(), None);
}

#[test]
fn recordings_follow_a_moved_data_folder() {
    let d = db();
    let m = d.create_meeting("Moved", "manual", "completed").unwrap();
    let root = std::env::temp_dir().join(format!("wisp-reloc-{}", std::process::id()));
    let new_dir = root.join("new/recordings");
    std::fs::create_dir_all(&new_dir).unwrap();
    std::fs::write(new_dir.join("r1-microphone.wav.enc"), b"x").unwrap();
    let rec = |channel: &str, path: &str| NewRecording {
        meeting_id: m.id.clone(),
        channel: channel.into(),
        path: path.into(),
        format: "wav".into(),
        sample_rate: 48_000,
        channels: 1,
        device_name: None,
    };
    let r = d.add_recording(&rec("microphone", "/old/place/recordings/r1-microphone.wav.enc")).unwrap();
    let gone = d.add_recording(&rec("system", "/old/place/recordings/missing.wav.enc")).unwrap();
    assert_eq!(d.relocate_recordings(&new_dir).unwrap(), 1);
    assert_eq!(d.get_recording(&r.id).unwrap().path, new_dir.join("r1-microphone.wav.enc").to_string_lossy());
    assert_eq!(d.get_recording(&gone.id).unwrap().path, "/old/place/recordings/missing.wav.enc", "never points at a file that isn't there");
    assert_eq!(d.relocate_recordings(&new_dir).unwrap(), 0);
    // A backup made on Windows, restored here.
    std::fs::write(new_dir.join("r2-system.wav.enc"), b"x").unwrap();
    let win = d.add_recording(&rec("system", r"C:\Users\me\AppData\Roaming\org.wisp.desktop\recordings\r2-system.wav.enc")).unwrap();
    assert_eq!(d.relocate_recordings(&new_dir).unwrap(), 1);
    assert_eq!(d.get_recording(&win.id).unwrap().path, new_dir.join("r2-system.wav.enc").to_string_lossy());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_named_voice_is_recognised_in_a_later_meeting() {
    let d = db();
    let sp = |k: &str, v: [f32; 3]| NewSpeaker { key: k.into(), channel: "system".into(), voice: Some(v.to_vec()) };
    let with = |start: i64, text: &str, speaker: &str| NewSegment { speaker: Some(speaker.into()), ..seg(start, text) };

    let a = d.create_meeting("Monday", "manual", "completed").unwrap();
    d.replace_transcript(&a.id, &[sp("s0", [1.0, 0.0, 0.0]), sp("s1", [0.0, 1.0, 0.0])], &[with(0, "hi", "s0"), with(1000, "hello", "s1")], "r")
        .unwrap();
    let first = d.speakers(&a.id).unwrap();
    assert!(first.iter().all(|s| s.has_voice && !s.recognized));
    assert_eq!(d.recognize_speakers(&a.id).unwrap(), 0, "nothing remembered yet");
    d.rename_speaker(&first[0].id, "Priya").unwrap();
    assert!(d.remember_voice(&first[0].id).unwrap());
    assert!(!d.remember_voice(&first[1].id).unwrap(), "no name, nothing to remember");
    assert_eq!(d.remembered_voices().unwrap().len(), 1);

    // A later meeting: Priya's voice is a little different, the other is new.
    let b = d.create_meeting("Tuesday", "manual", "completed").unwrap();
    d.replace_transcript(&b.id, &[sp("s0", [0.0, 0.0, 1.0]), sp("s1", [0.95, 0.1, 0.0])], &[with(0, "hey", "s0"), with(1000, "morning", "s1")], "r")
        .unwrap();
    assert_eq!(d.recognize_speakers(&b.id).unwrap(), 1);
    let second = d.speakers(&b.id).unwrap();
    assert_eq!(second[0].display_name, None, "an unknown voice stays Speaker 1");
    assert_eq!(second[1].display_name.as_deref(), Some("Priya"));
    assert!(second[1].recognized);
    assert!(!d.transcript_has_user_changes(&b.id).unwrap(), "a recognised name is not the user's change");

    // Confirming or correcting the name makes it the user's.
    d.rename_speaker(&second[1].id, "Priya").unwrap();
    assert!(!d.speakers(&b.id).unwrap()[1].recognized);
    assert!(d.remember_voice(&second[1].id).unwrap());
    assert_eq!(d.remembered_voices().unwrap()[0].samples, 2, "blended into the same voice");

    // Forgetting voices stops recognition.
    d.forget_all_voices().unwrap();
    let c = d.create_meeting("Wednesday", "manual", "completed").unwrap();
    d.replace_transcript(&c.id, &[sp("s0", [1.0, 0.0, 0.0])], &[with(0, "hi", "s0")], "r").unwrap();
    assert_eq!(d.recognize_speakers(&c.id).unwrap(), 0);
}

#[test]
fn the_list_shows_work_in_progress() {
    let d = db();
    let m = d.create_meeting("Sync", "manual", "completed").unwrap();
    let working = |d: &Db| d.list_meetings(&MeetingQuery::default()).unwrap()[0].working.clone();
    assert_eq!(working(&d), None);
    d.enqueue_job(&m.id, "index", false).unwrap();
    assert_eq!(working(&d), None, "background indexing doesn't count");
    let t = d.enqueue_job(&m.id, "transcribe", false).unwrap();
    d.enqueue_job(&m.id, "summarize", false).unwrap();
    assert_eq!(working(&d).as_deref(), Some("transcribe"));
    d.set_job_status(&t.id, "succeeded", None).unwrap();
    assert_eq!(working(&d).as_deref(), Some("summarize"));
}

#[test]
fn a_meeting_remembers_the_recording_choice() {
    let d = db();
    let m = d.create_meeting("Sync", "manual", "completed").unwrap();
    assert_eq!(d.get_meeting(&m.id).unwrap().audio_choice, None);
    d.set_audio_choice(&m.id, "keep").unwrap();
    assert_eq!(d.get_meeting(&m.id).unwrap().audio_choice.as_deref(), Some("keep"));
    assert!(d.set_audio_choice(&m.id, "maybe").is_err());
}

#[test]
fn an_edited_summary_keeps_its_text_and_is_marked() {
    let d = db();
    let m = d.create_meeting("Sync", "manual", "completed").unwrap();
    d.conn
        .execute(
            "INSERT INTO summaries (id, meeting_id, schema_version, payload_json, provider, model_id, prompt_version, created_at)
             VALUES ('s1', ?1, '1', '{\"summary\":\"Old\"}', 'local', 'm', 'p', '2026-01-01')",
            [&m.id],
        )
        .unwrap();
    assert!(!d.summary_edited(&m.id).unwrap());
    assert_eq!(d.edit_summary("s1", serde_json::json!({"summary": "Mine"})).unwrap(), m.id);
    let s = d.latest_summary(&m.id).unwrap().unwrap();
    assert_eq!(s.payload["summary"], "Mine");
    assert!(d.summary_edited(&m.id).unwrap());
    assert!(d.edit_summary("s1", serde_json::json!({"topics": []})).is_err());
}

#[test]
fn search_finds_words_typed_into_an_edited_summary() {
    let d = db();
    let m = d.create_meeting("Sync", "manual", "completed").unwrap();
    d.conn
        .execute(
            "INSERT INTO summaries (id, meeting_id, schema_version, payload_json, provider, model_id, prompt_version, created_at)
             VALUES ('s1', ?1, '1', '{\"summary\":\"Budget talk\"}', 'local', 'm', 'p', '2026-01-01')",
            [&m.id],
        )
        .unwrap();
    let q = |t: &str| SearchQuery { text: t.into(), ..Default::default() };
    assert_eq!(d.search(&q("pineapple")).unwrap().len(), 0);
    d.edit_summary("s1", serde_json::json!({"summary": "Budget talk", "document": "## Notes\n- pineapple launch"})).unwrap();
    assert_eq!(d.search(&q("pineapple")).unwrap().len(), 1);
    assert_eq!(d.search(&q("budget")).unwrap().len(), 0, "the edited version replaces the original in search");
}

#[test]
fn summaries_keep_their_history_and_an_old_one_can_come_back() {
    let mut d = db();
    let m = d.create_meeting("Sync", "manual", "completed").unwrap();
    let payload = |n: u32| serde_json::json!({"summary": format!("Version {n}"), "decisions": [{"description": format!("Decision {n}"), "status": "confirmed", "source_segment_ids": []}], "model_metadata": {"template": if n == 1 { "general" } else { "standup" }}});
    let dec = |n: u32| AiDecision { description: format!("Decision {n}"), status: "confirmed".into(), source_segment_ids: vec![] };
    for n in 1..=7 {
        d.save_intelligence(&m.id, &payload(n), "local", "qwen", "1", &[dec(n)], &[], None).unwrap();
    }
    let versions = d.summary_versions(&m.id).unwrap();
    assert_eq!(versions.len(), 7, "nothing is dropped");
    assert!(versions[0].current && !versions[1].current);
    let first = versions.last().unwrap().clone();
    assert_eq!(first.template.as_deref(), Some("general"));
    assert_eq!(d.summary(&first.id).unwrap().unwrap().payload["summary"], "Version 1");

    assert_eq!(d.restore_summary(&first.id).unwrap(), m.id);
    let now = d.latest_summary(&m.id).unwrap().unwrap();
    assert_eq!(now.payload["summary"], "Version 1");
    assert_eq!(d.decisions(&m.id).unwrap().iter().map(|x| x.description.as_str()).collect::<Vec<_>>(), ["Decision 1"]);
    let versions = d.summary_versions(&m.id).unwrap();
    assert_eq!(versions.len(), 8, "the replaced one stays in the history");
    assert_eq!(versions[0].restored_from.as_deref(), Some(first.created_at.as_str()));
    assert!(d.restore_summary("nope").is_err());
}
