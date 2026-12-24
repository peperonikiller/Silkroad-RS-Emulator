-- guild_id has no foreign key on purpose. If a guild disappears because all of
-- its characters were deleted, its items stay here and can be recovered.
CREATE TABLE local_guild_storage (
    guild_id integer PRIMARY KEY,
    gold bigint NOT NULL DEFAULT 0 CHECK (gold >= 0),
    -- The one member who has the storage open. A crash frees it at held_until.
    holder integer,
    held_until timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE local_guild_storage_items (
    guild_id integer NOT NULL REFERENCES local_guild_storage(guild_id) ON DELETE RESTRICT,
    slot smallint NOT NULL CHECK (slot BETWEEN 0 AND 209),
    item_obj_id integer NOT NULL,
    upgrade_level smallint NOT NULL DEFAULT 0,
    variance bigint,
    amount smallint NOT NULL DEFAULT 1 CHECK (amount > 0),
    durability integer CHECK (durability >= 0),
    magic bigint[] NOT NULL DEFAULT '{}' CHECK (cardinality(magic) <= 11),
    advanced smallint NOT NULL DEFAULT 0 CHECK (advanced BETWEEN 0 AND 255),
    sockets bigint[] NOT NULL DEFAULT '{-1,-1,-1}'
        CHECK (array_ndims(sockets) = 1 AND cardinality(sockets) = 3 AND array_position(sockets, NULL) IS NULL),
    PRIMARY KEY (guild_id, slot)
);
