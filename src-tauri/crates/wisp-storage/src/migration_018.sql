-- v18: the agenda from a calendar invite (its description as plain text,
-- without the call app's joining block), on upcoming events and on the
-- meeting recorded during one. Attendee JSON may now mark the organizer
-- (`"organizer": true`); older rows simply don't.
ALTER TABLE calendar_events ADD COLUMN agenda TEXT;
ALTER TABLE meetings ADD COLUMN calendar_agenda TEXT;
