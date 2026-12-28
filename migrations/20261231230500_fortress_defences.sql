-- What a guild buys for its fortress: people, structures and guards.
-- Bits of the employed people: 1 battle aide, 2 smith, 4 trainer.
ALTER TABLE local_fortress ADD COLUMN employed smallint NOT NULL DEFAULT 0 CHECK (employed BETWEEN 0 AND 7);
-- A structure without a row is whole and has its first form.
CREATE TABLE local_fortress_structure (
 server_id integer NOT NULL,
 fortress_id smallint NOT NULL,
 -- Row of eventzonedata.txt.
 structure_id smallint NOT NULL,
 -- Its form, a row of the character data.
 ref_id integer NOT NULL CHECK (ref_id > 0),
 -- Health that it lost in the last war.
 missing integer NOT NULL DEFAULT 0 CHECK (missing >= 0),
 -- When it can be upgraded again, in the clock of the server.
 ready_at timestamp,
 PRIMARY KEY (server_id, fortress_id, structure_id),
 FOREIGN KEY (server_id, fortress_id) REFERENCES local_fortress ON DELETE CASCADE
);
-- Guards that wait for the next war or fight in the one that runs.
CREATE TABLE local_fortress_guard (
 id bigserial PRIMARY KEY,
 server_id integer NOT NULL,
 fortress_id smallint NOT NULL,
 guild_id integer NOT NULL REFERENCES local_guild(id) ON DELETE CASCADE,
 ref_id integer NOT NULL CHECK (ref_id > 0),
 region integer NOT NULL CHECK (region BETWEEN 0 AND 65535),
 x real NOT NULL,
 y real NOT NULL,
 z real NOT NULL,
 FOREIGN KEY (server_id, fortress_id) REFERENCES local_fortress ON DELETE CASCADE
);
CREATE INDEX local_fortress_guard_fortress ON local_fortress_guard (server_id, fortress_id);
CREATE INDEX local_fortress_guard_guild ON local_fortress_guard (guild_id);
-- All of it goes with the guild, whichever way that loses the fortress.
CREATE FUNCTION local_fortress_clear_defences() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    DELETE FROM local_fortress_structure WHERE server_id = OLD.server_id AND fortress_id = OLD.fortress_id;
    DELETE FROM local_fortress_guard WHERE server_id = OLD.server_id AND fortress_id = OLD.fortress_id;
    NEW.employed := 0;
    RETURN NEW;
END $$;
CREATE TRIGGER local_fortress_clear_defences BEFORE UPDATE OF guild_id ON local_fortress
    FOR EACH ROW WHEN (OLD.guild_id IS DISTINCT FROM NEW.guild_id)
    EXECUTE FUNCTION local_fortress_clear_defences();
