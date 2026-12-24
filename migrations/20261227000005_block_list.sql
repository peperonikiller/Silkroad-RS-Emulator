-- Players that a character keeps away. Kind 0 blocks letters, 1 whispers and 2
-- applications to a listed party. The IDs survive a change of name.
CREATE TABLE IF NOT EXISTS character_block (
    character_id integer NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
    kind smallint NOT NULL CHECK (kind BETWEEN 0 AND 2),
    blocked_id integer NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
    created timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (character_id, kind, blocked_id),
    CHECK (character_id <> blocked_id)
);
CREATE INDEX IF NOT EXISTS character_block_blocked ON character_block(blocked_id);
