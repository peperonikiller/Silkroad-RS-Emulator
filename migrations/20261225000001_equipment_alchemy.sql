-- Magic option words use the client's packed id/value representation.
-- Keep the one-time advanced bonus separate from the base upgrade level.
ALTER TABLE character_items
    ADD COLUMN sockets bigint[] NOT NULL DEFAULT '{-1,-1,-1}'
        CHECK (array_ndims(sockets) = 1 AND cardinality(sockets) = 3 AND array_position(sockets,NULL) IS NULL),
    ADD COLUMN magic bigint[] NOT NULL DEFAULT '{}' CHECK (cardinality(magic) <= 11),
    ADD COLUMN advanced smallint NOT NULL DEFAULT 0 CHECK (advanced BETWEEN 0 AND 255);
ALTER TABLE account_chest_items
    ADD COLUMN sockets bigint[] NOT NULL DEFAULT '{-1,-1,-1}'
        CHECK (array_ndims(sockets) = 1 AND cardinality(sockets) = 3 AND array_position(sockets,NULL) IS NULL),
    ADD COLUMN magic bigint[] NOT NULL DEFAULT '{}' CHECK (cardinality(magic) <= 11),
    ADD COLUMN advanced smallint NOT NULL DEFAULT 0 CHECK (advanced BETWEEN 0 AND 255);
