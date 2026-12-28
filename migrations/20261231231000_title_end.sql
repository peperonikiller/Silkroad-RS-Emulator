-- When a title from a crest item ends. Empty for a title that stays.
ALTER TABLE character_titles ADD COLUMN expires_at timestamptz;
