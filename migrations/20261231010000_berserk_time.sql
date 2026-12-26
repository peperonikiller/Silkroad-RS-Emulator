-- 3: a longer berserk. Its `percent` holds the seconds.
ALTER TABLE character_boosters DROP CONSTRAINT character_boosters_kind_check;
ALTER TABLE character_boosters ADD CONSTRAINT character_boosters_kind_check CHECK (kind IN (1, 2, 3));
-- How often the potion that comes with it can still be taken.
ALTER TABLE character_boosters ADD COLUMN refills SMALLINT NOT NULL DEFAULT 0 CHECK (refills >= 0);
