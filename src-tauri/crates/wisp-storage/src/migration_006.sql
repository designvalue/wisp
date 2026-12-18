-- v6: translations of the summary, decisions and action items (ML-05, FR-20.10).
-- Each row keeps the exact text it was translated from: when that text
-- changes (an edited action, a new summary) the row no longer applies.
CREATE TABLE intel_translations (
    meeting_id   TEXT NOT NULL REFERENCES meetings (id) ON DELETE CASCADE,
    key          TEXT NOT NULL,
    source_text  TEXT NOT NULL,
    text         TEXT NOT NULL,
    PRIMARY KEY (meeting_id, key)
);
