-- What each member did in a guild war. The guild window shows the sum over all wars of
-- the guild. guild_id is the side of the member, who may have changed the guild since.
CREATE TABLE local_guild_war_member (
    character_id integer NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
    guild_id integer NOT NULL,
    war_id integer NOT NULL REFERENCES local_guild_war(id) ON DELETE CASCADE,
    points integer NOT NULL DEFAULT 0 CHECK (points >= 0),
    kills integer NOT NULL DEFAULT 0 CHECK (kills >= 0),
    deaths integer NOT NULL DEFAULT 0 CHECK (deaths >= 0),
    PRIMARY KEY (character_id, guild_id, war_id)
);
CREATE INDEX local_guild_war_member_war ON local_guild_war_member(war_id);
