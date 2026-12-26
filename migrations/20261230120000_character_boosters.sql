-- Experience and skill experience scrolls that are still running, one of each kind.
CREATE TABLE character_boosters (
    character_id INTEGER NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
    -- 1 experience, 2 skill experience
    kind SMALLINT NOT NULL CHECK (kind IN (1, 2)),
    item_ref_id INTEGER NOT NULL,
    percent INTEGER NOT NULL CHECK (percent > 0),
    expires_at_ms BIGINT NOT NULL,
    PRIMARY KEY (character_id, kind)
);
