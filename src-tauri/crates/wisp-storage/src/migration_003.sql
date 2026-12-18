-- v3 (Wisp 0.3): a transcription job may replace user corrections only when
-- the user confirmed it for that job.
ALTER TABLE processing_jobs ADD COLUMN replace_edits INTEGER NOT NULL DEFAULT 0;
