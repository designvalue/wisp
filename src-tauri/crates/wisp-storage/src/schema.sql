-- Wisp local database, schema version 1.
-- See docs/DATABASE.md. Meetings own their recordings, transcript segments,
-- notes, summaries, decisions and action items (ON DELETE CASCADE), so deleting
-- a meeting removes every derived row. Evidence links are JSON arrays of
-- transcript_segments.id values.

CREATE TABLE meetings (
    id           TEXT PRIMARY KEY,
    title        TEXT NOT NULL,
    status       TEXT NOT NULL CHECK (status IN
                   ('recording', 'paused', 'processing', 'completed', 'failed', 'cancelled', 'recovered')),
    source       TEXT NOT NULL CHECK (source IN ('manual', 'auto', 'import')),
    started_at   TEXT NOT NULL,
    ended_at     TEXT,
    duration_ms  INTEGER NOT NULL DEFAULT 0,
    favorite     INTEGER NOT NULL DEFAULT 0,
    archived     INTEGER NOT NULL DEFAULT 0,
    folder       TEXT,
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);
CREATE INDEX meetings_started_at ON meetings (started_at DESC);

CREATE TABLE recordings (
    id           TEXT PRIMARY KEY,
    meeting_id   TEXT NOT NULL REFERENCES meetings (id) ON DELETE CASCADE,
    channel      TEXT NOT NULL CHECK (channel IN ('microphone', 'system', 'combined')),
    path         TEXT NOT NULL,
    format       TEXT NOT NULL,
    sample_rate  INTEGER NOT NULL,
    channels     INTEGER NOT NULL,
    duration_ms  INTEGER NOT NULL DEFAULT 0,
    bytes        INTEGER NOT NULL DEFAULT 0,
    device_name  TEXT,
    retained     INTEGER NOT NULL DEFAULT 1,
    created_at   TEXT NOT NULL
);
CREATE INDEX recordings_meeting ON recordings (meeting_id);

CREATE TABLE speakers (
    id            TEXT PRIMARY KEY,
    meeting_id    TEXT NOT NULL REFERENCES meetings (id) ON DELETE CASCADE,
    label         TEXT NOT NULL,          -- "Speaker 1" until the user confirms a name
    display_name  TEXT
);

CREATE TABLE transcript_segments (
    id              TEXT PRIMARY KEY,
    meeting_id      TEXT NOT NULL REFERENCES meetings (id) ON DELETE CASCADE,
    speaker_id      TEXT REFERENCES speakers (id) ON DELETE SET NULL,
    channel         TEXT NOT NULL CHECK (channel IN ('microphone', 'system', 'combined')),
    start_ms        INTEGER NOT NULL,
    end_ms          INTEGER NOT NULL,
    language        TEXT,
    text            TEXT NOT NULL,
    translated_text TEXT,
    confidence      REAL,
    overlap         INTEGER NOT NULL DEFAULT 0,
    model_revision  TEXT,
    created_at      TEXT NOT NULL
);
CREATE INDEX transcript_segments_meeting ON transcript_segments (meeting_id, start_ms);

CREATE TABLE notes (
    meeting_id  TEXT PRIMARY KEY REFERENCES meetings (id) ON DELETE CASCADE,
    body_md     TEXT NOT NULL DEFAULT '',
    updated_at  TEXT NOT NULL
);

CREATE TABLE summaries (
    id              TEXT PRIMARY KEY,
    meeting_id      TEXT NOT NULL REFERENCES meetings (id) ON DELETE CASCADE,
    schema_version  TEXT NOT NULL,
    payload_json    TEXT NOT NULL,
    provider        TEXT NOT NULL,
    model_id        TEXT NOT NULL,
    prompt_version  TEXT NOT NULL,
    created_at      TEXT NOT NULL
);

CREATE TABLE decisions (
    id                  TEXT PRIMARY KEY,
    meeting_id          TEXT NOT NULL REFERENCES meetings (id) ON DELETE CASCADE,
    description         TEXT NOT NULL,
    status              TEXT NOT NULL CHECK (status IN ('confirmed', 'suggested')),
    origin              TEXT NOT NULL CHECK (origin IN ('ai', 'user')),
    source_segment_ids  TEXT NOT NULL DEFAULT '[]',
    created_at          TEXT NOT NULL
);

CREATE TABLE action_items (
    id                  TEXT PRIMARY KEY,
    meeting_id          TEXT REFERENCES meetings (id) ON DELETE CASCADE,
    title               TEXT NOT NULL,
    owner               TEXT,
    due_date            TEXT,
    status              TEXT NOT NULL CHECK (status IN
                          ('open', 'in_progress', 'completed', 'blocked', 'cancelled')),
    origin              TEXT NOT NULL CHECK (origin IN ('ai', 'user')),
    confirmed           INTEGER NOT NULL DEFAULT 1,  -- AI actions are suggestions until confirmed
    source_segment_ids  TEXT NOT NULL DEFAULT '[]',
    created_at          TEXT NOT NULL,
    updated_at          TEXT NOT NULL
);
CREATE INDEX action_items_meeting ON action_items (meeting_id);
CREATE INDEX action_items_status ON action_items (status);

CREATE TABLE tags (
    id    TEXT PRIMARY KEY,
    name  TEXT NOT NULL UNIQUE
);

CREATE TABLE meeting_tags (
    meeting_id  TEXT NOT NULL REFERENCES meetings (id) ON DELETE CASCADE,
    tag_id      TEXT NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
    PRIMARY KEY (meeting_id, tag_id)
);

CREATE TABLE processing_jobs (
    id          TEXT PRIMARY KEY,
    meeting_id  TEXT NOT NULL REFERENCES meetings (id) ON DELETE CASCADE,
    kind        TEXT NOT NULL,
    status      TEXT NOT NULL CHECK (status IN ('queued', 'running', 'succeeded', 'failed', 'cancelled')),
    attempts    INTEGER NOT NULL DEFAULT 0,
    error       TEXT,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

CREATE TABLE settings (
    key    TEXT PRIMARY KEY,
    value  TEXT NOT NULL      -- JSON
);

-- Local-only audit trail of privacy-relevant events (recording started/stopped,
-- audio deleted, exports). Never transmitted.
CREATE TABLE privacy_events (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    at          TEXT NOT NULL,
    kind        TEXT NOT NULL,
    meeting_id  TEXT,
    detail      TEXT
);
