-- v15: names from the call app. While recording, Wisp notes who the call app
-- (Teams, Zoom…) showed in the call and when it showed them talking; after
-- transcription those moments name the call's speakers. `name_source` says
-- where a name Wisp set came from ('voice' or 'call'); NULL means the user
-- typed it (or there is none).
ALTER TABLE speakers ADD COLUMN name_source TEXT;
UPDATE speakers SET name_source = 'voice' WHERE recognized = 1 AND display_name IS NOT NULL;

CREATE TABLE call_people (
    meeting_id  TEXT NOT NULL REFERENCES meetings (id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    app         TEXT NOT NULL,
    PRIMARY KEY (meeting_id, name)
);

CREATE TABLE call_talking (
    meeting_id  TEXT NOT NULL REFERENCES meetings (id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    start_ms    INTEGER NOT NULL,
    end_ms      INTEGER NOT NULL
);
CREATE INDEX call_talking_meeting ON call_talking (meeting_id, start_ms);
