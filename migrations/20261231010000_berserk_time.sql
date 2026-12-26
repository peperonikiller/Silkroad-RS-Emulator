-- 3: a longer berserk. Its `percent` holds the seconds.
ALTER TABLE character_boosters DROP CONSTRAINT character_boosters_kind_check;
ALTER TABLE character_boosters ADD CONSTRAINT character_boosters_kind_check CHECK (kind IN (1, 2, 3));
