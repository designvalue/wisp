-- v4 (Wisp 0.4): per-job options (AI template, output language, run now).
ALTER TABLE processing_jobs ADD COLUMN options TEXT NOT NULL DEFAULT '{}';
CREATE INDEX summaries_meeting ON summaries (meeting_id, created_at);
CREATE INDEX decisions_meeting ON decisions (meeting_id);
