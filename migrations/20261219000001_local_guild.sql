-- Local Rust client guilds. Commands are serialized inside the calling transaction.
CREATE TABLE IF NOT EXISTS local_guild (
 id serial PRIMARY KEY, server_id integer NOT NULL, name varchar(16) NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS local_guild_name ON local_guild(server_id, lower(name));
CREATE TABLE IF NOT EXISTS local_guild_member (
 character_id integer PRIMARY KEY REFERENCES characters(id) ON DELETE RESTRICT,
 guild_id integer NOT NULL REFERENCES local_guild(id) ON DELETE CASCADE,
 grade smallint NOT NULL CHECK (grade BETWEEN 1 AND 3)
);
CREATE UNIQUE INDEX IF NOT EXISTS local_guild_master ON local_guild_member(guild_id) WHERE grade=3;
CREATE TABLE IF NOT EXISTS local_guild_invite (
 character_id integer PRIMARY KEY REFERENCES characters(id) ON DELETE CASCADE,
 guild_id integer NOT NULL REFERENCES local_guild(id) ON DELETE CASCADE,
 sender integer NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
 expires timestamptz NOT NULL DEFAULT now()+interval '24 hours'
);

CREATE OR REPLACE FUNCTION local_guild_command(actor integer, op integer, expected integer, arg text)
RETURNS text LANGUAGE plpgsql AS $$
DECLARE
 realm integer; g integer; r integer; dest integer; dr integer; pending integer;
BEGIN
 PERFORM pg_advisory_xact_lock(781036721);
 SELECT server_id INTO realm FROM characters WHERE id=actor AND deletion_end IS NULL;
 IF NOT FOUND THEN RETURN 'Character unavailable'; END IF;
 SELECT guild_id,grade INTO g,r FROM local_guild_member WHERE character_id=actor;
 DELETE FROM local_guild_invite WHERE expires<=now();
 SELECT guild_id INTO pending FROM local_guild_invite WHERE character_id=actor;
 IF op=1 THEN
   IF g IS NOT NULL OR pending IS NOT NULL THEN RETURN 'Already a member or invited'; END IF;
   IF arg !~ '^[A-Za-z][A-Za-z0-9_]{2,15}$' THEN RETURN 'Use 3-16 letters, digits or underscores. Start with a letter.'; END IF;
   IF EXISTS(SELECT 1 FROM local_guild WHERE server_id=realm AND lower(name)=lower(arg)) THEN RETURN 'Guild name taken'; END IF;
   INSERT INTO local_guild(server_id,name) VALUES(realm,arg) RETURNING id INTO g;
   INSERT INTO local_guild_member VALUES(actor,g,3);
   RETURN 'Guild created';
 ELSIF op IN (3,4) THEN
   IF g IS NOT NULL OR pending IS DISTINCT FROM expected THEN RETURN 'Invitation unavailable'; END IF;
   IF op=3 THEN
     IF (SELECT count(*) FROM local_guild_member WHERE guild_id=pending)>=50 THEN RETURN 'Guild is full'; END IF;
     INSERT INTO local_guild_member VALUES(actor,pending,1);
   END IF;
   DELETE FROM local_guild_invite WHERE character_id=actor;
   RETURN CASE WHEN op=3 THEN 'Invitation accepted' ELSE 'Invitation declined' END;
 END IF;
 IF g IS DISTINCT FROM expected OR g IS NULL THEN RETURN 'Refresh your guild'; END IF;
 IF op=8 THEN
   IF r=3 THEN RETURN 'Transfer leadership first'; END IF;
   DELETE FROM local_guild_invite WHERE sender=actor;
   DELETE FROM local_guild_member WHERE character_id=actor;
   RETURN 'Left guild';
 ELSIF op=10 THEN
   IF r<>3 OR EXISTS(SELECT 1 FROM local_guild_member WHERE guild_id=g AND character_id<>actor)
   THEN RETURN 'Only the last member and master can disband'; END IF;
   DELETE FROM local_guild WHERE id=g;
   RETURN 'Guild disbanded';
 END IF;
 IF r<2 THEN RETURN 'Officer permission required'; END IF;
 SELECT id INTO dest FROM characters WHERE server_id=realm AND lower(charname)=lower(arg) AND deletion_end IS NULL;
 IF dest IS NULL OR dest=actor THEN RETURN 'Choose another character'; END IF;
 IF op=2 THEN
   IF EXISTS(SELECT 1 FROM local_guild_member WHERE character_id=dest) OR EXISTS(SELECT 1 FROM local_guild_invite WHERE character_id=dest)
   THEN RETURN 'Character is already a member or invited'; END IF;
   IF (SELECT count(*) FROM local_guild_member WHERE guild_id=g)>=50 THEN RETURN 'Guild is full'; END IF;
   INSERT INTO local_guild_invite(character_id,guild_id,sender) VALUES(dest,g,actor);
   RETURN 'Invitation sent';
 END IF;
 SELECT grade INTO dr FROM local_guild_member WHERE character_id=dest AND guild_id=g;
 IF dr IS NULL OR dr>=r THEN RETURN 'Invalid member or insufficient rank'; END IF;
 IF op=7 THEN
   DELETE FROM local_guild_invite WHERE sender=dest;
   DELETE FROM local_guild_member WHERE character_id=dest;
   RETURN 'Member removed';
 END IF;
 IF r<>3 THEN RETURN 'Guild master required'; END IF;
 IF op=9 THEN
   UPDATE local_guild_member SET grade=2 WHERE character_id=actor;
   UPDATE local_guild_member SET grade=3 WHERE character_id=dest;
   RETURN 'Leadership transferred';
 ELSIF (op=5 AND dr=1) OR (op=6 AND dr=2) THEN
   IF op=6 THEN DELETE FROM local_guild_invite WHERE sender=dest; END IF;
   UPDATE local_guild_member SET grade=3-dr WHERE character_id=dest;
   RETURN 'Rank updated';
 END IF;
 RETURN 'Invalid guild command';
END $$;
