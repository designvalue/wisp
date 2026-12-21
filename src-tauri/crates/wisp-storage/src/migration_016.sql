-- v16: Wisp AI's action items go straight to the to-do list (no review step).
-- Items still waiting for review become to-dos. An AI item the user removes
-- is remembered for its meeting, so making the summary again doesn't bring
-- it back.
UPDATE action_items SET confirmed = 1 WHERE origin = 'ai' AND confirmed = 0;

CREATE TABLE removed_actions (
    meeting_id  TEXT NOT NULL REFERENCES meetings (id) ON DELETE CASCADE,
    title       TEXT NOT NULL,
    removed_at  TEXT NOT NULL
);
CREATE INDEX removed_actions_meeting ON removed_actions (meeting_id);
