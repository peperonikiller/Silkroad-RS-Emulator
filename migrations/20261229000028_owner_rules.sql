-- Arena rewards count for the whole account, whichever character plays.
CREATE TABLE account_event_claims (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    event VARCHAR(64) NOT NULL,
    period TIMESTAMP NOT NULL,
    uses INTEGER NOT NULL CHECK (uses > 0),
    PRIMARY KEY (user_id, event)
);
INSERT INTO account_event_claims (user_id, event, period, uses)
SELECT DISTINCT ON (c.user_id) c.user_id, e.event, e.period, sum(e.uses)::integer
FROM character_event_claims e JOIN characters c ON c.id = e.character_id
WHERE e.event = 'arena' GROUP BY c.user_id, e.event, e.period ORDER BY c.user_id, e.period DESC;
DELETE FROM character_event_claims WHERE event = 'arena';

-- Every guild war ends 30 days after its start at the latest.
UPDATE local_guild_war SET ends_at = least(ends_at, started_at + interval '30 days')
WHERE ended_at IS NULL AND (ends_at IS NULL OR ends_at > started_at + interval '30 days');
ALTER TABLE local_guild_war ALTER COLUMN ends_at SET DEFAULT now() + interval '30 days';
ALTER TABLE local_guild_war ADD CONSTRAINT local_guild_war_has_an_end CHECK (ended_at IS NOT NULL OR ends_at IS NOT NULL);

-- Taxes that nobody collected go with the guild that owned the fortress. This
-- runs inside the transaction that removes the guild, whichever way it goes.
CREATE FUNCTION local_fortress_clear_taxes() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    DELETE FROM local_fortress_income WHERE server_id = OLD.server_id AND fortress_id = OLD.fortress_id;
    NEW.tax_income := 0;
    RETURN NEW;
END $$;
CREATE TRIGGER local_fortress_clear_taxes BEFORE UPDATE OF guild_id ON local_fortress
    FOR EACH ROW WHEN (OLD.guild_id IS NOT NULL AND NEW.guild_id IS NULL)
    EXECUTE FUNCTION local_fortress_clear_taxes();
-- Leftovers of guilds that are gone already.
DELETE FROM local_fortress_income i WHERE NOT EXISTS (
    SELECT 1 FROM local_fortress f
    WHERE f.server_id = i.server_id AND f.fortress_id = i.fortress_id AND f.guild_id IS NOT NULL);
UPDATE local_fortress SET tax_income = 0 WHERE guild_id IS NULL;
