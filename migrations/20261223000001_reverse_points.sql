-- The three personal bookmarks and the most recent recall and death locations.
CREATE TABLE character_reverse_points (
    character_id INTEGER NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
    point SMALLINT NOT NULL CHECK (point BETWEEN 0 AND 4),
    region INTEGER NOT NULL CHECK (region BETWEEN 0 AND 65535),
    x REAL NOT NULL,
    y REAL NOT NULL,
    z REAL NOT NULL,
    PRIMARY KEY (character_id, point)
);
