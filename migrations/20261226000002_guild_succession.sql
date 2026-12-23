-- A deleted character keeps its row. Deletion becomes final when deletion_end
-- has passed and can be cancelled until then, so nothing changes before that.
CREATE INDEX IF NOT EXISTS characters_deletion_end ON characters(deletion_end) WHERE deletion_end IS NOT NULL;

-- Frees the seats of finally deleted characters. A guild left without a master
-- goes to its highest ranking member, then the lowest character ID. Members who
-- are being deleted themselves come last. Only a guild without members is
-- disbanded. The agent calls this before guild requests and logs each row, which
-- also repairs guilds that lost their master before this migration.
CREATE OR REPLACE FUNCTION local_guild_succession()
RETURNS TABLE(affected integer, outcome text, person integer) LANGUAGE plpgsql AS $$
DECLARE
 g integer; gone integer; heir integer; guilds integer[] := ARRAY[]::integer[];
BEGIN
 IF NOT EXISTS (SELECT 1 FROM characters c JOIN local_guild_member m ON m.character_id=c.id
   WHERE c.deletion_end<=now())
 THEN RETURN; END IF;
 PERFORM pg_advisory_xact_lock(781036721);
 -- The row lock waits for a cancellation in progress and then sees its result.
 FOR gone,g IN SELECT c.id,m.guild_id FROM local_guild_member m JOIN characters c ON c.id=m.character_id
   WHERE c.deletion_end<=now() ORDER BY c.id FOR UPDATE OF c
 LOOP
   DELETE FROM local_guild_invite WHERE sender=gone OR character_id=gone;
   DELETE FROM local_guild_member WHERE character_id=gone;
   IF NOT g=ANY(guilds) THEN guilds := array_append(guilds,g); END IF;
   affected := g; outcome := 'Seat freed'; person := gone;
   RETURN NEXT;
 END LOOP;
 FOREACH g IN ARRAY guilds LOOP
   IF EXISTS (SELECT 1 FROM local_guild_member m WHERE m.guild_id=g AND m.grade=3) THEN CONTINUE; END IF;
   SELECT m.character_id INTO heir FROM local_guild_member m JOIN characters c ON c.id=m.character_id
     WHERE m.guild_id=g ORDER BY c.deletion_end IS NOT NULL,m.grade DESC,m.character_id LIMIT 1;
   affected := g; person := heir;
   IF heir IS NULL THEN
     DELETE FROM local_guild WHERE id=g;
     outcome := 'Disbanded';
   ELSE
     UPDATE local_guild_member SET grade=3,rights=31 WHERE character_id=heir;
     outcome := 'Promoted';
   END IF;
   RETURN NEXT;
 END LOOP;
END $$;
