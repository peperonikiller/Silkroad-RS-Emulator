-- A timed cosmetic appearance shares the scroll transaction and expiry clock.
ALTER TABLE character_boosters DROP CONSTRAINT character_boosters_kind_check;
ALTER TABLE character_boosters ADD CONSTRAINT character_boosters_kind_check CHECK (kind BETWEEN 1 AND 7);
