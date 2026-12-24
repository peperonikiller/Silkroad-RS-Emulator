-- How often a character entered a battlefield on its last day there. The gate
-- is a reference of teleportdata.txt, the day is a UTC day.
CREATE TABLE character_dungeon_entries (
    character_id integer NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
    gate smallint NOT NULL,
    day date NOT NULL,
    entries smallint NOT NULL CHECK (entries >= 0),
    PRIMARY KEY (character_id, gate)
);
