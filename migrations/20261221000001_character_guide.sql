-- Preserve the character-spawn baseline for existing and newly created characters.
-- Signed BIGINT stores the wire mask bit-for-bit, including flag 63.
ALTER TABLE characters ADD COLUMN IF NOT EXISTS guide_flags BIGINT NOT NULL DEFAULT 8388823;
