-- A locked item stays in the bag of its character. No other item table needs the column,
-- because a locked item cannot get there.
ALTER TABLE character_items ADD COLUMN locked boolean NOT NULL DEFAULT false;
