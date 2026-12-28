-- Unix seconds at which a character can use a recipe again. 0 is at once.
ALTER TABLE character_recipes ADD COLUMN ready_at bigint NOT NULL DEFAULT 0;
