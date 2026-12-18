-- v10: calendars (FR-18.01). Upcoming events from the calendars the user
-- connected (macOS Calendar, an ICS link, Google, Microsoft), replaced on
-- each sync. Event descriptions are never stored. A meeting recorded during
-- an event keeps that event's attendees, as hints when naming speakers.
CREATE TABLE calendar_events (
  id         TEXT PRIMARY KEY,
  source_id  TEXT NOT NULL,
  uid        TEXT NOT NULL,
  title      TEXT NOT NULL,
  starts_at  TEXT NOT NULL,
  ends_at    TEXT NOT NULL,
  all_day    INTEGER NOT NULL DEFAULT 0,
  location   TEXT,
  join_url   TEXT,
  attendees  TEXT NOT NULL DEFAULT '[]',
  calendar   TEXT NOT NULL DEFAULT ''
);
CREATE INDEX calendar_events_time ON calendar_events(starts_at, ends_at);
CREATE INDEX calendar_events_source ON calendar_events(source_id);

ALTER TABLE meetings ADD COLUMN calendar_event TEXT;
ALTER TABLE meetings ADD COLUMN calendar_attendees TEXT NOT NULL DEFAULT '[]';
