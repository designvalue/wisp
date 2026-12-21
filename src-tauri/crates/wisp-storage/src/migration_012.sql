-- v12: remembered voices (ADR 0014). Each meeting speaker keeps the
-- voiceprint speaker detection made for it (little-endian f32s), so a name
-- the user gives can be remembered; `recognized` marks a name Wisp set from
-- a remembered voice rather than one the user typed. `voices` holds the
-- voices the user named, to recognise them in later meetings. Everything
-- stays in this encrypted database; nothing is sent anywhere.
ALTER TABLE speakers ADD COLUMN voice BLOB;
ALTER TABLE speakers ADD COLUMN recognized INTEGER NOT NULL DEFAULT 0;

CREATE TABLE voices (
  id         TEXT PRIMARY KEY,
  name       TEXT NOT NULL,
  embedding  BLOB NOT NULL,
  samples    INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE UNIQUE INDEX voices_name ON voices (name COLLATE NOCASE);
