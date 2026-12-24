-- The role of a guild member as the client numbers it, 0 for none. The master
-- never has one, whichever way the rank was reached.
ALTER TABLE local_guild_member ADD COLUMN role smallint NOT NULL DEFAULT 0 CHECK (role IN (0, 1, 2, 4, 8, 16, 32));
CREATE FUNCTION local_guild_master_role() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.grade = 3 THEN
        NEW.role := 0;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER local_guild_master_role BEFORE INSERT OR UPDATE ON local_guild_member
    FOR EACH ROW EXECUTE FUNCTION local_guild_master_role();
