-- How many Caves of Discipline each fortress opened on its last day with one.
CREATE TABLE local_fortress_cave (
    server_id INTEGER NOT NULL,
    fortress_id SMALLINT NOT NULL,
    day DATE NOT NULL,
    created SMALLINT NOT NULL CHECK (created > 0),
    PRIMARY KEY (server_id, fortress_id)
);
