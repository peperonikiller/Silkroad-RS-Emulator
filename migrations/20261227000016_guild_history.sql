-- What a guild spent its points on. The kind is a row of the client's text table.
CREATE TABLE local_guild_spending (
    id bigserial PRIMARY KEY,
    guild_id integer NOT NULL REFERENCES local_guild(id) ON DELETE CASCADE,
    spent_at timestamptz NOT NULL DEFAULT now(),
    name text NOT NULL,
    points integer NOT NULL CHECK (points > 0),
    kind smallint NOT NULL CHECK (kind BETWEEN 0 AND 8)
);
CREATE INDEX local_guild_spending_guild ON local_guild_spending(guild_id, id DESC);
-- The last vote for a new master. A guild cannot start one after the other.
CREATE TABLE local_guild_election (
    guild_id integer PRIMARY KEY REFERENCES local_guild(id) ON DELETE CASCADE,
    started_at timestamptz NOT NULL DEFAULT now()
);
