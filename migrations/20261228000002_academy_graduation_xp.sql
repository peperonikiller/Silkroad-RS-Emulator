-- Existing graduates do not get a retroactive reward.
ALTER TABLE academy_graduation ADD COLUMN pending_xp integer NOT NULL DEFAULT 0 CHECK (pending_xp >= 0);
