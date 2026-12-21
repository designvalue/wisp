-- v14: an edited summary is searched as the user wrote it. Summaries are
-- edited in place (payload_json.document, Markdown), so keyword search
-- refreshes its row on update too.
CREATE TRIGGER search_summary_au AFTER UPDATE OF payload_json ON summaries BEGIN
    DELETE FROM search_fts WHERE rowid = new.rowid * 8 + 4;
    INSERT INTO search_fts (rowid, text, kind, meeting_id, ref_id)
    VALUES (
        new.rowid * 8 + 4,
        CASE WHEN coalesce(json_extract(new.payload_json, '$.document'), '') <> ''
        THEN json_extract(new.payload_json, '$.document')
        ELSE
            coalesce(json_extract(new.payload_json, '$.summary'), '') || char(10) ||
            coalesce((SELECT group_concat(coalesce(json_extract(value, '$.title'), '') || ' — ' || coalesce(json_extract(value, '$.description'), ''), char(10))
                      FROM json_each(new.payload_json, '$.topics')), '') || char(10) ||
            coalesce((SELECT group_concat(json_extract(value, '$.description'), char(10)) FROM json_each(new.payload_json, '$.blockers')), '') || char(10) ||
            coalesce((SELECT group_concat(json_extract(value, '$.description'), char(10)) FROM json_each(new.payload_json, '$.open_questions')), '') || char(10) ||
            coalesce((SELECT group_concat(json_extract(value, '$.description'), char(10)) FROM json_each(new.payload_json, '$.follow_ups')), '')
        END,
        'summary', new.meeting_id, new.id
    );
END;
