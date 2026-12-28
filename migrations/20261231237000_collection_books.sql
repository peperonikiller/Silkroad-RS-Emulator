-- The talismans that a character has put into the collection book, one bit for each page.
CREATE TABLE character_collections (
    character_id integer NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
    theme smallint NOT NULL CHECK (theme > 0),
    pages integer NOT NULL CHECK (pages > 0),
    started_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (character_id, theme)
);
