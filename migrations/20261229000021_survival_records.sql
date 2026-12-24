-- Games in the survival arena. kind: 0 party, 1 solo. matching: 0 to 2.
CREATE TABLE character_survival_records (
    character_id integer NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
    kind smallint NOT NULL CHECK (kind BETWEEN 0 AND 1),
    matching smallint NOT NULL CHECK (matching BETWEEN 0 AND 2),
    wins integer NOT NULL DEFAULT 0,
    draws integer NOT NULL DEFAULT 0,
    losses integer NOT NULL DEFAULT 0,
    PRIMARY KEY (character_id, kind, matching)
);
