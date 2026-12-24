-- Who owns a fortress of a server and what its shops collect.
CREATE TABLE IF NOT EXISTS local_fortress (
 server_id integer NOT NULL,
 fortress_id smallint NOT NULL CHECK (fortress_id IN (1, 3, 4, 6)),
 -- One fortress for each guild. A disbanded guild leaves it without an owner.
 guild_id integer UNIQUE REFERENCES local_guild(id) ON DELETE SET NULL,
 tax_rate smallint NOT NULL DEFAULT 0 CHECK (tax_rate BETWEEN 0 AND 20),
 introduction text NOT NULL DEFAULT '',
 tax_income bigint NOT NULL DEFAULT 0 CHECK (tax_income >= 0),
 PRIMARY KEY (server_id, fortress_id)
);
-- One row for each taxed trade, so that customers never wait for each other.
-- The owner's next look at the taxes adds the rows to tax_income.
CREATE TABLE IF NOT EXISTS local_fortress_income (
 id bigserial PRIMARY KEY,
 server_id integer NOT NULL,
 fortress_id smallint NOT NULL,
 amount bigint NOT NULL CHECK (amount > 0)
);
CREATE INDEX IF NOT EXISTS local_fortress_income_fortress ON local_fortress_income (server_id, fortress_id);
