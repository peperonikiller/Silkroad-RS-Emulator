-- An alliance ends with its leading guild. A guild belongs to at most one.
CREATE TABLE local_alliance (
    id serial PRIMARY KEY,
    leader integer NOT NULL UNIQUE REFERENCES local_guild(id) ON DELETE CASCADE
);
CREATE TABLE local_alliance_guild (
    guild_id integer PRIMARY KEY REFERENCES local_guild(id) ON DELETE CASCADE,
    alliance_id integer NOT NULL REFERENCES local_alliance(id) ON DELETE CASCADE
);
CREATE INDEX local_alliance_guild_alliance ON local_alliance_guild(alliance_id);
