-- The contest of the job unions in the Egypt temple. Group 0 is Anubis with
-- Isis, group 1 Haroeris with Seth. Union 1 is merchants and hunters, 2 thieves.
CREATE TABLE local_temple_points (
    server_id integer NOT NULL,
    shrine_group smallint NOT NULL CHECK (shrine_group IN (0, 1)),
    union_id smallint NOT NULL CHECK (union_id IN (1, 2)),
    points bigint NOT NULL DEFAULT 0 CHECK (points >= 0),
    PRIMARY KEY (server_id, shrine_group, union_id)
);
-- The last period of each group. The points were compared when it began, and
-- a restart or a clock that is set back must not compare them again. The time is
-- the clock of the machine, like the schedule in the configuration.
CREATE TABLE local_temple_period (
    server_id integer NOT NULL,
    shrine_group smallint NOT NULL CHECK (shrine_group IN (0, 1)),
    starts_at timestamp NOT NULL,
    -- 0 nobody, 1 merchants and hunters, 2 thieves, 3 everybody.
    entrants smallint NOT NULL CHECK (entrants BETWEEN 0 AND 3),
    PRIMARY KEY (server_id, shrine_group)
);
