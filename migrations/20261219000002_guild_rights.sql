-- 1.696 authority flags. Officer is the local display rank for delegated members.
ALTER TABLE local_guild_member ADD COLUMN IF NOT EXISTS rights integer;
UPDATE local_guild_member SET rights=CASE grade WHEN 3 THEN 31 WHEN 2 THEN 3 ELSE 0 END WHERE rights IS NULL;
ALTER TABLE local_guild_member ALTER COLUMN rights SET NOT NULL;
ALTER TABLE local_guild_member DROP CONSTRAINT IF EXISTS guild_authority;
ALTER TABLE local_guild_member ADD CONSTRAINT guild_authority CHECK (
 (grade=3 AND rights=31) OR (grade=2 AND rights BETWEEN 1 AND 31) OR (grade=1 AND rights=0)
);

CREATE OR REPLACE FUNCTION local_guild_command(actor integer, op integer, expected integer, arg text)
RETURNS text LANGUAGE plpgsql AS $$
DECLARE
 powers integer; change text; target_id integer; mask integer; seen integer[] := ARRAY[]::integer[];
 realm integer; g integer; r integer; dest integer; dr integer; pending integer;
BEGIN
 PERFORM pg_advisory_xact_lock(781036721);
 SELECT server_id INTO realm FROM characters WHERE id=actor AND deletion_end IS NULL;
 IF NOT FOUND THEN RETURN 'Character unavailable'; END IF;
 SELECT guild_id,grade,rights INTO g,r,powers FROM local_guild_member WHERE character_id=actor;
 DELETE FROM local_guild_invite WHERE expires<=now();
 SELECT guild_id INTO pending FROM local_guild_invite WHERE character_id=actor;
 IF op=1 THEN
   IF g IS NOT NULL OR pending IS NOT NULL THEN RETURN 'Already a member or invited'; END IF;
   IF arg !~ '^[A-Za-z][A-Za-z0-9_]{2,15}$' THEN RETURN 'Use 3-16 letters, digits or underscores. Start with a letter.'; END IF;
   IF EXISTS(SELECT 1 FROM local_guild WHERE server_id=realm AND lower(name)=lower(arg)) THEN RETURN 'Guild name taken'; END IF;
   INSERT INTO local_guild(server_id,name) VALUES(realm,arg) RETURNING id INTO g;
   INSERT INTO local_guild_member VALUES(actor,g,3,31);
   RETURN 'Guild created';
 ELSIF op IN (3,4) THEN
   IF g IS NOT NULL OR pending IS DISTINCT FROM expected THEN RETURN 'Invitation unavailable'; END IF;
   IF op=3 THEN
     IF (SELECT count(*) FROM local_guild_member WHERE guild_id=pending)>=50 THEN RETURN 'Guild is full'; END IF;
     INSERT INTO local_guild_member VALUES(actor,pending,1,0);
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
 IF op=11 THEN
   IF r<>3 THEN RETURN 'Guild master required'; END IF;
   -- Validate the entire native batch before writing any rows.
   IF arg IS NULL OR arg='' OR cardinality(string_to_array(arg,','))>49 THEN RETURN 'Invalid permissions'; END IF;
   FOREACH change IN ARRAY string_to_array(arg,',') LOOP
     IF change !~ '^[1-9][0-9]{0,9}:[0-9]{1,2}$' THEN RETURN 'Invalid permissions'; END IF;
     IF split_part(change,':',1)::bigint>2147483647 THEN RETURN 'Invalid member'; END IF;
     target_id := split_part(change,':',1)::integer;
     mask := split_part(change,':',2)::integer;
     IF mask>31 OR target_id=ANY(seen) THEN RETURN 'Invalid permissions'; END IF;
     IF NOT EXISTS (SELECT 1 FROM local_guild_member m JOIN characters c ON c.id=m.character_id
       WHERE m.guild_id=g AND m.character_id=target_id AND m.grade<3 AND c.deletion_end IS NULL AND c.server_id=realm)
     THEN RETURN 'Invalid member'; END IF;
     seen := array_append(seen,target_id);
   END LOOP;
   FOREACH change IN ARRAY string_to_array(arg,',') LOOP
     target_id := split_part(change,':',1)::integer;
     mask := split_part(change,':',2)::integer;
     IF (mask & 1)=0 THEN DELETE FROM local_guild_invite WHERE sender=target_id; END IF;
     UPDATE local_guild_member SET rights=mask,grade=CASE WHEN mask=0 THEN 1 ELSE 2 END
       WHERE character_id=target_id AND guild_id=g;
   END LOOP;
   RETURN 'Permissions updated';
 END IF;
 IF op=2 AND (powers & 1)=0 THEN RETURN 'Invite permission required'; END IF;
 IF op=7 AND (powers & 2)=0 THEN RETURN 'Remove permission required'; END IF;
 IF op=9 THEN
   SELECT id INTO dest FROM characters WHERE server_id=realm AND id::text=arg AND deletion_end IS NULL;
 ELSE
   SELECT id INTO dest FROM characters WHERE server_id=realm AND lower(charname)=lower(arg) AND deletion_end IS NULL;
 END IF;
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
   DELETE FROM local_guild_invite WHERE sender=actor;
   UPDATE local_guild_member SET grade=1,rights=0 WHERE character_id=actor;
   UPDATE local_guild_member SET grade=3,rights=31 WHERE character_id=dest;
   RETURN 'Leadership transferred';
 ELSIF (op=5 AND dr=1) OR (op=6 AND dr=2) THEN
   IF op=6 THEN DELETE FROM local_guild_invite WHERE sender=dest; END IF;
   UPDATE local_guild_member SET grade=3-dr,rights=CASE WHEN op=5 THEN 3 ELSE 0 END WHERE character_id=dest;
   RETURN 'Rank updated';
 END IF;
 RETURN 'Invalid guild command';
END $$;
