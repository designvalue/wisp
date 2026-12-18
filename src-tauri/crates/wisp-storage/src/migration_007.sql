-- v7: keyword search across meetings (FR-15.01).
-- One FTS5 index with the trigram tokenizer: it matches any 3+ character
-- substring, so Tamil, Hindi, CJK and Latin text all work without a
-- per-language word splitter. Triggers keep it in step with the source
-- tables; deleting a meeting (and its cascade) removes its rows.
-- rowid = source rowid * 8 + kind code, so a row is found without a scan:
-- 1 line, 2 title, 3 notes, 4 summary, 5 action, 6 decision, 7 translated summary text.
CREATE VIRTUAL TABLE search_fts USING fts5(
    text,
    kind UNINDEXED,
    meeting_id UNINDEXED,
    ref_id UNINDEXED,
    start_ms UNINDEXED,
    tokenize = 'trigram'
);

-- Transcript lines (with their translation, so either language finds them).
CREATE TRIGGER search_seg_ai AFTER INSERT ON transcript_segments BEGIN
    INSERT INTO search_fts (rowid, text, kind, meeting_id, ref_id, start_ms)
    VALUES (new.rowid * 8 + 1, new.text || char(10) || coalesce(new.translated_text, ''), 'line', new.meeting_id, new.id, new.start_ms);
END;
CREATE TRIGGER search_seg_au AFTER UPDATE OF text, translated_text ON transcript_segments BEGIN
    DELETE FROM search_fts WHERE rowid = old.rowid * 8 + 1;
    INSERT INTO search_fts (rowid, text, kind, meeting_id, ref_id, start_ms)
    VALUES (new.rowid * 8 + 1, new.text || char(10) || coalesce(new.translated_text, ''), 'line', new.meeting_id, new.id, new.start_ms);
END;
CREATE TRIGGER search_seg_ad AFTER DELETE ON transcript_segments BEGIN
    DELETE FROM search_fts WHERE rowid = old.rowid * 8 + 1;
END;

-- Meeting titles.
CREATE TRIGGER search_meeting_ai AFTER INSERT ON meetings BEGIN
    INSERT INTO search_fts (rowid, text, kind, meeting_id, ref_id) VALUES (new.rowid * 8 + 2, new.title, 'title', new.id, new.id);
END;
CREATE TRIGGER search_meeting_au AFTER UPDATE OF title ON meetings BEGIN
    DELETE FROM search_fts WHERE rowid = old.rowid * 8 + 2;
    INSERT INTO search_fts (rowid, text, kind, meeting_id, ref_id) VALUES (new.rowid * 8 + 2, new.title, 'title', new.id, new.id);
END;
CREATE TRIGGER search_meeting_ad AFTER DELETE ON meetings BEGIN
    DELETE FROM search_fts WHERE rowid = old.rowid * 8 + 2;
END;

-- The user's notes.
CREATE TRIGGER search_notes_ai AFTER INSERT ON notes BEGIN
    INSERT INTO search_fts (rowid, text, kind, meeting_id, ref_id) VALUES (new.rowid * 8 + 3, new.body_md, 'notes', new.meeting_id, new.meeting_id);
END;
CREATE TRIGGER search_notes_au AFTER UPDATE OF body_md ON notes BEGIN
    DELETE FROM search_fts WHERE rowid = old.rowid * 8 + 3;
    INSERT INTO search_fts (rowid, text, kind, meeting_id, ref_id) VALUES (new.rowid * 8 + 3, new.body_md, 'notes', new.meeting_id, new.meeting_id);
END;
CREATE TRIGGER search_notes_ad AFTER DELETE ON notes BEGIN
    DELETE FROM search_fts WHERE rowid = old.rowid * 8 + 3;
END;

-- Summaries: the summary, topics, blockers, questions and follow-ups.
-- Older summaries stay indexed but search returns only the newest.
CREATE TRIGGER search_summary_ai AFTER INSERT ON summaries BEGIN
    INSERT INTO search_fts (rowid, text, kind, meeting_id, ref_id)
    VALUES (
        new.rowid * 8 + 4,
        coalesce(json_extract(new.payload_json, '$.summary'), '') || char(10) ||
        coalesce((SELECT group_concat(coalesce(json_extract(value, '$.title'), '') || ' — ' || coalesce(json_extract(value, '$.description'), ''), char(10))
                  FROM json_each(new.payload_json, '$.topics')), '') || char(10) ||
        coalesce((SELECT group_concat(json_extract(value, '$.description'), char(10)) FROM json_each(new.payload_json, '$.blockers')), '') || char(10) ||
        coalesce((SELECT group_concat(json_extract(value, '$.description'), char(10)) FROM json_each(new.payload_json, '$.open_questions')), '') || char(10) ||
        coalesce((SELECT group_concat(json_extract(value, '$.description'), char(10)) FROM json_each(new.payload_json, '$.follow_ups')), ''),
        'summary', new.meeting_id, new.id
    );
END;
CREATE TRIGGER search_summary_ad AFTER DELETE ON summaries BEGIN
    DELETE FROM search_fts WHERE rowid = old.rowid * 8 + 4;
END;

-- Action items (title and owner) and decisions.
CREATE TRIGGER search_action_ai AFTER INSERT ON action_items WHEN new.meeting_id IS NOT NULL BEGIN
    INSERT INTO search_fts (rowid, text, kind, meeting_id, ref_id)
    VALUES (new.rowid * 8 + 5, new.title || coalesce(' — ' || new.owner, ''), 'action', new.meeting_id, new.id);
END;
CREATE TRIGGER search_action_au AFTER UPDATE OF title, owner ON action_items BEGIN
    DELETE FROM search_fts WHERE rowid = old.rowid * 8 + 5;
    INSERT INTO search_fts (rowid, text, kind, meeting_id, ref_id)
    SELECT new.rowid * 8 + 5, new.title || coalesce(' — ' || new.owner, ''), 'action', new.meeting_id, new.id WHERE new.meeting_id IS NOT NULL;
END;
CREATE TRIGGER search_action_ad AFTER DELETE ON action_items BEGIN
    DELETE FROM search_fts WHERE rowid = old.rowid * 8 + 5;
END;
CREATE TRIGGER search_decision_ai AFTER INSERT ON decisions BEGIN
    INSERT INTO search_fts (rowid, text, kind, meeting_id, ref_id) VALUES (new.rowid * 8 + 6, new.description, 'decision', new.meeting_id, new.id);
END;
CREATE TRIGGER search_decision_ad AFTER DELETE ON decisions BEGIN
    DELETE FROM search_fts WHERE rowid = old.rowid * 8 + 6;
END;

-- Translated summary, decision and action texts.
CREATE TRIGGER search_intel_tr_ai AFTER INSERT ON intel_translations BEGIN
    INSERT INTO search_fts (rowid, text, kind, meeting_id, ref_id) VALUES (new.rowid * 8 + 7, new.text, 'translation', new.meeting_id, new.key);
END;
CREATE TRIGGER search_intel_tr_au AFTER UPDATE OF text ON intel_translations BEGIN
    DELETE FROM search_fts WHERE rowid = old.rowid * 8 + 7;
    INSERT INTO search_fts (rowid, text, kind, meeting_id, ref_id) VALUES (new.rowid * 8 + 7, new.text, 'translation', new.meeting_id, new.key);
END;
CREATE TRIGGER search_intel_tr_ad AFTER DELETE ON intel_translations BEGIN
    DELETE FROM search_fts WHERE rowid = old.rowid * 8 + 7;
END;

-- Index what is already there.
INSERT INTO search_fts (rowid, text, kind, meeting_id, ref_id, start_ms)
    SELECT rowid * 8 + 1, text || char(10) || coalesce(translated_text, ''), 'line', meeting_id, id, start_ms FROM transcript_segments;
INSERT INTO search_fts (rowid, text, kind, meeting_id, ref_id) SELECT rowid * 8 + 2, title, 'title', id, id FROM meetings;
INSERT INTO search_fts (rowid, text, kind, meeting_id, ref_id) SELECT rowid * 8 + 3, body_md, 'notes', meeting_id, meeting_id FROM notes;
INSERT INTO search_fts (rowid, text, kind, meeting_id, ref_id)
    SELECT rowid * 8 + 4,
        coalesce(json_extract(payload_json, '$.summary'), '') || char(10) ||
        coalesce((SELECT group_concat(coalesce(json_extract(value, '$.title'), '') || ' — ' || coalesce(json_extract(value, '$.description'), ''), char(10))
                  FROM json_each(payload_json, '$.topics')), '') || char(10) ||
        coalesce((SELECT group_concat(json_extract(value, '$.description'), char(10)) FROM json_each(payload_json, '$.blockers')), '') || char(10) ||
        coalesce((SELECT group_concat(json_extract(value, '$.description'), char(10)) FROM json_each(payload_json, '$.open_questions')), '') || char(10) ||
        coalesce((SELECT group_concat(json_extract(value, '$.description'), char(10)) FROM json_each(payload_json, '$.follow_ups')), ''),
        'summary', meeting_id, id
    FROM summaries;
INSERT INTO search_fts (rowid, text, kind, meeting_id, ref_id)
    SELECT rowid * 8 + 5, title || coalesce(' — ' || owner, ''), 'action', meeting_id, id FROM action_items WHERE meeting_id IS NOT NULL;
INSERT INTO search_fts (rowid, text, kind, meeting_id, ref_id) SELECT rowid * 8 + 6, description, 'decision', meeting_id, id FROM decisions;
INSERT INTO search_fts (rowid, text, kind, meeting_id, ref_id) SELECT rowid * 8 + 7, text, 'translation', meeting_id, key FROM intel_translations;
