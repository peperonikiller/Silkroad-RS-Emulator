-- Guild level, points and notice, and what each member gave and is called.
ALTER TABLE local_guild
    ADD COLUMN level smallint NOT NULL DEFAULT 1 CHECK (level BETWEEN 1 AND 5),
    ADD COLUMN points integer NOT NULL DEFAULT 0 CHECK (points >= 0),
    ADD COLUMN notice_title text NOT NULL DEFAULT '',
    ADD COLUMN notice text NOT NULL DEFAULT '';
ALTER TABLE local_guild_member
    ADD COLUMN contribution integer NOT NULL DEFAULT 0 CHECK (contribution >= 0),
    ADD COLUMN title varchar(12) NOT NULL DEFAULT '';
