-- What a fellow pet has beside the columns of character_pets. Its gear and skill
-- books are in character_pet_items, in slots 0 to 13.
CREATE TABLE character_fellows (
    pet_id bigint PRIMARY KEY REFERENCES character_pets(id) ON DELETE CASCADE,
    level smallint NOT NULL CHECK (level BETWEEN 1 AND 255),
    satiety integer NOT NULL CHECK (satiety >= 0),
    -- Skill points for its master, and the experience toward the next one.
    stored_sp bigint NOT NULL DEFAULT 0 CHECK (stored_sp BETWEEN 0 AND 4294967295),
    sp_rest integer NOT NULL DEFAULT 0 CHECK (sp_rest BETWEEN 0 AND 65535),
    -- One bit for each skill that it uses by itself.
    auto_skills bigint NOT NULL DEFAULT 63 CHECK (auto_skills BETWEEN 0 AND 4294967295),
    -- Unix seconds. Until then it does not get hungry.
    full_until bigint NOT NULL DEFAULT 0,
    rested_at bigint NOT NULL DEFAULT 0 CHECK (rested_at >= 0),
    hunger_ns bigint NOT NULL DEFAULT 0 CHECK (hunger_ns BETWEEN 0 AND 299999999999)
);
