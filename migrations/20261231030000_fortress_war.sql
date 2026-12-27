-- Guilds that applied for the next war. The rows stay until the war that they
-- fight in is over, so a restart or a week without a war costs nobody the fee twice.
CREATE TABLE local_fortress_applicant (
    guild_id integer PRIMARY KEY REFERENCES local_guild(id) ON DELETE CASCADE,
    server_id integer NOT NULL,
    fortress_id smallint NOT NULL CHECK (fortress_id IN (1, 3, 4, 6)),
    -- 0 attacks, 1 defends.
    side smallint NOT NULL CHECK (side IN (0, 1)),
    fee bigint NOT NULL CHECK (fee >= 0),
    applied_at timestamptz NOT NULL DEFAULT now(),
    -- The beginning of the war that they fight in. Empty until that war begins.
    war timestamp
);
CREATE INDEX local_fortress_applicant_fortress ON local_fortress_applicant (server_id, fortress_id);
-- The war that runs. The times are the clock of the machine, like the schedule
-- in the configuration. The row goes when the owner is stored.
CREATE TABLE local_fortress_war (
    server_id integer NOT NULL,
    fortress_id smallint NOT NULL CHECK (fortress_id IN (1, 3, 4, 6)),
    starts_at timestamp NOT NULL,
    ends_at timestamp NOT NULL CHECK (ends_at > starts_at),
    -- Somebody destroyed the heart. The holder is gone if that guild disbanded.
    taken boolean NOT NULL DEFAULT false,
    holder integer REFERENCES local_guild(id) ON DELETE SET NULL,
    PRIMARY KEY (server_id, fortress_id)
);
-- The beginning of the last war for a fortress that is over. A clock that
-- repeats an hour must not start it again after a restart.
CREATE TABLE local_fortress_war_over (
    server_id integer NOT NULL,
    fortress_id smallint NOT NULL CHECK (fortress_id IN (1, 3, 4, 6)),
    starts_at timestamp NOT NULL,
    PRIMARY KEY (server_id, fortress_id)
);
