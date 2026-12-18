-- v11: spaces. Meetings are organised into spaces the user creates
-- ("Client A", "Personal"...). "My Space" always exists and can't be
-- deleted; a meeting with no space_id is in My Space. Deleting a space moves
-- its meetings to My Space (never deletes them).
CREATE TABLE spaces (
  id         TEXT PRIMARY KEY,
  name       TEXT NOT NULL,
  position   INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL
);
INSERT INTO spaces (id, name, position, created_at)
  VALUES ('my-space', 'My Space', 0, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));

ALTER TABLE meetings ADD COLUMN space_id TEXT;
CREATE INDEX meetings_space ON meetings(space_id);
