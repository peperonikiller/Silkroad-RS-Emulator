-- A war between two guilds. The second one accepted. NULL in ends_at means that
-- only the masters or the points end it. A war is open until ended_at is set.
CREATE TABLE local_guild_war (
    id serial PRIMARY KEY,
    guild_a integer NOT NULL REFERENCES local_guild(id) ON DELETE CASCADE,
    guild_b integer NOT NULL REFERENCES local_guild(id) ON DELETE CASCADE,
    victory smallint NOT NULL CHECK (victory BETWEEN 0 AND 7),
    points_a integer NOT NULL DEFAULT 0 CHECK (points_a >= 0),
    points_b integer NOT NULL DEFAULT 0 CHECK (points_b >= 0),
    started_at timestamptz NOT NULL DEFAULT now(),
    ends_at timestamptz,
    ended_at timestamptz,
    -- NULL for an open war and for a draw.
    winner integer,
    CHECK (guild_a <> guild_b)
);
-- Two guilds have at most one open war, whoever asked for it.
CREATE UNIQUE INDEX local_guild_war_open
    ON local_guild_war (least(guild_a, guild_b), greatest(guild_a, guild_b)) WHERE ended_at IS NULL;
CREATE INDEX local_guild_war_a ON local_guild_war(guild_a);
CREATE INDEX local_guild_war_b ON local_guild_war(guild_b);
