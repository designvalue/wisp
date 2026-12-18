-- v2 (Wisp 0.3): speaker labels and transcript editing.
-- Speakers belong to a channel (microphone = in the room, system = on the call).
ALTER TABLE speakers ADD COLUMN channel TEXT NOT NULL DEFAULT 'microphone'
    CHECK (channel IN ('microphone', 'system', 'combined'));
ALTER TABLE speakers ADD COLUMN position INTEGER NOT NULL DEFAULT 0;
CREATE INDEX speakers_meeting ON speakers (meeting_id, position);
-- A segment the user corrected by hand (never silently overwritten).
ALTER TABLE transcript_segments ADD COLUMN edited INTEGER NOT NULL DEFAULT 0;
