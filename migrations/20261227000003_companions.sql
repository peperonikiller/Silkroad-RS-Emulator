-- One row per used pet scroll. The scroll item carries the id in its variance
-- column, so the pet and its bag follow the scroll through every bag move.
CREATE TABLE character_pets (
    id bigint PRIMARY KEY CHECK (id > 0),
    character_id integer NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
    scroll_ref integer NOT NULL,
    model_ref integer NOT NULL,
    name varchar(16) NOT NULL DEFAULT '',
    settings bigint NOT NULL DEFAULT 0 CHECK (settings BETWEEN 0 AND 4294967295),
    -- Unix seconds.
    expires_at bigint NOT NULL
);

CREATE INDEX character_pets_character_id_index ON character_pets (character_id);

-- The item columns match character_items.
CREATE TABLE character_pet_items (
    pet_id bigint NOT NULL REFERENCES character_pets(id) ON DELETE CASCADE,
    slot smallint NOT NULL CHECK (slot BETWEEN 0 AND 254),
    item_obj_id integer NOT NULL,
    upgrade_level smallint NOT NULL DEFAULT 0,
    variance bigint,
    amount smallint NOT NULL DEFAULT 1 CHECK (amount > 0),
    durability integer CHECK (durability >= 0),
    magic bigint[] NOT NULL DEFAULT '{}' CHECK (cardinality(magic) <= 11),
    advanced smallint NOT NULL DEFAULT 0 CHECK (advanced BETWEEN 0 AND 255),
    sockets bigint[] NOT NULL DEFAULT '{-1,-1,-1}'
        CHECK (array_ndims(sockets) = 1 AND cardinality(sockets) = 3 AND array_position(sockets, NULL) IS NULL),
    PRIMARY KEY (pet_id, slot)
);
