-- The client takes 2 to 12 letters for a guild (UIIT_MSG_GUILDERR_INVALID_GUILDNAME_LEN, 00C3C274).
-- Only the check for new guilds changes. Longer names that exist stay as they are.
DO $$
DECLARE
 body text := pg_get_functiondef('local_guild_command(integer,integer,integer,text)'::regprocedure);
BEGIN
 IF position('{2,15}' IN body) = 0 THEN RAISE EXCEPTION 'local_guild_command has another name check'; END IF;
 EXECUTE replace(replace(body, '{2,15}', '{1,11}'), 'Use 3-16 letters', 'Use 2-12 letters');
END $$;
