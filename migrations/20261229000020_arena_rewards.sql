-- Finished arena matches that brought a character a reward on this day.
CREATE TABLE character_arena_rewards (
    character_id integer NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
    day date NOT NULL,
    matches integer NOT NULL CHECK (matches > 0),
    PRIMARY KEY (character_id, day)
);
