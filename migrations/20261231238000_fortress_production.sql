-- What the smith of a fortress makes. One order at a time for each fortress.
CREATE TABLE local_fortress_production (
 server_id integer NOT NULL,
 fortress_id smallint NOT NULL,
 item_id integer NOT NULL CHECK (item_id > 0),
 -- What nobody has collected yet.
 amount smallint NOT NULL CHECK (amount > 0),
 -- In the clock of the server.
 started_at timestamp NOT NULL,
 seconds integer NOT NULL CHECK (seconds >= 0),
 PRIMARY KEY (server_id, fortress_id),
 FOREIGN KEY (server_id, fortress_id) REFERENCES local_fortress ON DELETE CASCADE
);
-- It belongs to the guild that paid, so it goes with the guild like the rest.
CREATE FUNCTION local_fortress_clear_production() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    DELETE FROM local_fortress_production WHERE server_id = OLD.server_id AND fortress_id = OLD.fortress_id;
    RETURN NEW;
END $$;
CREATE TRIGGER local_fortress_clear_production BEFORE UPDATE OF guild_id ON local_fortress
    FOR EACH ROW WHEN (OLD.guild_id IS DISTINCT FROM NEW.guild_id)
    EXECUTE FUNCTION local_fortress_clear_production();
