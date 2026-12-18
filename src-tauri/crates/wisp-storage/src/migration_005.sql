-- v5 (Build 4): transcript translation. `transcript_segments.translated_text`
-- already exists; this records which language it is in, per meeting.
ALTER TABLE meetings ADD COLUMN translation_language TEXT;
