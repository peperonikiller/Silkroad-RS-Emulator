-- One public result per world boss. No private instances or account identifiers.
CREATE TABLE world_unique_result (
    server_id integer NOT NULL,
    ref_id integer NOT NULL,
    killer text,
    defeated_ms bigint NOT NULL,
    PRIMARY KEY (server_id, ref_id)
);
