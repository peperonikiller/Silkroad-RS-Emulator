-- The decoration that a character's stall shows. It stays until another one is used.
CREATE TABLE character_stall_decorations (
    character_id integer PRIMARY KEY REFERENCES characters(id) ON DELETE CASCADE,
    item_ref_id integer NOT NULL CHECK (item_ref_id > 0)
);
