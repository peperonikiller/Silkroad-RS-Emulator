-- The timed speed drug that a character keeps across sessions. Some developers
-- created this table by hand before the migration existed.
CREATE TABLE IF NOT EXISTS character_active_buffs (
    character_id INTEGER PRIMARY KEY REFERENCES characters(id) ON DELETE CASCADE,
    skill_id INTEGER NOT NULL,
    bonus_percent INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL,
    expires_at_ms BIGINT NOT NULL
);
