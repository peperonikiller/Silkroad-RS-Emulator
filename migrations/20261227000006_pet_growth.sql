-- Only attack pets use these. The level is part of the model.
ALTER TABLE character_pets
    ADD COLUMN experience bigint NOT NULL DEFAULT 0 CHECK (experience >= 0),
    ADD COLUMN hunger integer NOT NULL DEFAULT 10000 CHECK (hunger BETWEEN 0 AND 10000);
