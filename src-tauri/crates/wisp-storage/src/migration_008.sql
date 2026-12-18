-- v8: search by meaning (FR-15.02/03). Passages of each meeting (transcript
-- windows, summary, decisions, actions, notes) with an embedding from the
-- local search model, stored with sqlite-vec. Deleting a meeting deletes its
-- passages (FK) and their vectors (trigger).
CREATE TABLE search_passages (
    id          INTEGER PRIMARY KEY,
    meeting_id  TEXT NOT NULL REFERENCES meetings (id) ON DELETE CASCADE,
    kind        TEXT NOT NULL,
    ref_id      TEXT NOT NULL,
    start_ms    INTEGER,
    end_ms      INTEGER,
    text        TEXT NOT NULL
);
CREATE INDEX search_passages_meeting ON search_passages (meeting_id);

CREATE VIRTUAL TABLE search_vec USING vec0 (embedding float[512] distance_metric=cosine);

CREATE TRIGGER search_passages_ad AFTER DELETE ON search_passages BEGIN
    DELETE FROM search_vec WHERE rowid = old.id;
END;

-- What each meeting was indexed from, so a changed meeting is indexed again.
CREATE TABLE search_index_state (
    meeting_id  TEXT PRIMARY KEY REFERENCES meetings (id) ON DELETE CASCADE,
    model       TEXT NOT NULL,
    signature   TEXT NOT NULL,
    passages    INTEGER NOT NULL,
    indexed_at  TEXT NOT NULL
);
