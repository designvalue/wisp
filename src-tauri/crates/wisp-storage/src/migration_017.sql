-- v17: memory can hold organisations (companies, banks, clients, partners),
-- e.g. "SIB" as a company rather than a person or a term. SQLite can't change
-- a CHECK in place, so memory_entries is rebuilt. memory_sources (which
-- points at it) is set aside and put back first, so no ON DELETE CASCADE
-- runs and no source is lost.
DROP TRIGGER memory_sources_ad;
CREATE TABLE memory_sources_keep AS SELECT memory_id, meeting_id, segment_ids FROM memory_sources;
DROP TABLE memory_sources;

CREATE TABLE memory_entries_new (
  id          TEXT PRIMARY KEY,
  kind        TEXT NOT NULL CHECK (kind IN ('person', 'organization', 'project', 'topic', 'term', 'preference')),
  subject     TEXT NOT NULL,
  detail      TEXT NOT NULL,
  status      TEXT NOT NULL DEFAULT 'suggested' CHECK (status IN ('suggested', 'active', 'disabled', 'dismissed')),
  origin      TEXT NOT NULL CHECK (origin IN ('ai', 'user')),
  invalidated INTEGER NOT NULL DEFAULT 0,
  created_at  TEXT NOT NULL,
  updated_at  TEXT NOT NULL
);
INSERT INTO memory_entries_new (id, kind, subject, detail, status, origin, invalidated, created_at, updated_at)
  SELECT id, kind, subject, detail, status, origin, invalidated, created_at, updated_at FROM memory_entries;
DROP TABLE memory_entries;
ALTER TABLE memory_entries_new RENAME TO memory_entries;
CREATE INDEX memory_entries_status ON memory_entries(status, kind);

CREATE TABLE memory_sources (
  memory_id   TEXT NOT NULL REFERENCES memory_entries(id) ON DELETE CASCADE,
  meeting_id  TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
  segment_ids TEXT NOT NULL DEFAULT '[]',
  PRIMARY KEY (memory_id, meeting_id)
);
INSERT INTO memory_sources (memory_id, meeting_id, segment_ids) SELECT memory_id, meeting_id, segment_ids FROM memory_sources_keep;
DROP TABLE memory_sources_keep;
CREATE INDEX memory_sources_meeting ON memory_sources(meeting_id);

-- A source went away (its meeting was deleted).
CREATE TRIGGER memory_sources_ad AFTER DELETE ON memory_sources BEGIN
  UPDATE memory_entries SET invalidated = 1 WHERE id = old.memory_id;
  DELETE FROM memory_entries
   WHERE id = old.memory_id AND origin = 'ai' AND status IN ('suggested', 'dismissed')
     AND NOT EXISTS (SELECT 1 FROM memory_sources WHERE memory_id = old.memory_id);
END;
