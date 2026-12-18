-- v9: persistent memory (FR-17). Lasting facts about people, projects,
-- topics and terms that Wisp AI suggests from meetings (the user approves
-- each one) or the user writes (preferences). Every AI entry keeps the
-- meetings it came from; deleting a source meeting invalidates the entry,
-- and AI entries that never became the user's (suggested or dismissed) are
-- removed with their last source.
CREATE TABLE memory_entries (
  id          TEXT PRIMARY KEY,
  kind        TEXT NOT NULL CHECK (kind IN ('person', 'project', 'topic', 'term', 'preference')),
  subject     TEXT NOT NULL,
  detail      TEXT NOT NULL,
  status      TEXT NOT NULL DEFAULT 'suggested' CHECK (status IN ('suggested', 'active', 'disabled', 'dismissed')),
  origin      TEXT NOT NULL CHECK (origin IN ('ai', 'user')),
  invalidated INTEGER NOT NULL DEFAULT 0,
  created_at  TEXT NOT NULL,
  updated_at  TEXT NOT NULL
);
CREATE INDEX memory_entries_status ON memory_entries(status, kind);

CREATE TABLE memory_sources (
  memory_id   TEXT NOT NULL REFERENCES memory_entries(id) ON DELETE CASCADE,
  meeting_id  TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
  segment_ids TEXT NOT NULL DEFAULT '[]',
  PRIMARY KEY (memory_id, meeting_id)
);
CREATE INDEX memory_sources_meeting ON memory_sources(meeting_id);

-- A source went away (its meeting was deleted).
CREATE TRIGGER memory_sources_ad AFTER DELETE ON memory_sources BEGIN
  UPDATE memory_entries SET invalidated = 1 WHERE id = old.memory_id;
  DELETE FROM memory_entries
   WHERE id = old.memory_id AND origin = 'ai' AND status IN ('suggested', 'dismissed')
     AND NOT EXISTS (SELECT 1 FROM memory_sources WHERE memory_id = old.memory_id);
END;
