-- The winner of a decided vote who could not become master yet, because the old
-- or the new master still had the guild storage open. NULL once that is done.
ALTER TABLE local_guild_election ADD COLUMN winner integer;
