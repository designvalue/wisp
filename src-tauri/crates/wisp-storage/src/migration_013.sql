-- v13: the user's choice for a meeting's recording once its transcript is
-- ready: 'keep' or 'delete'. NULL means not asked yet.
ALTER TABLE meetings ADD COLUMN audio_choice TEXT CHECK (audio_choice IN ('keep', 'delete'));
