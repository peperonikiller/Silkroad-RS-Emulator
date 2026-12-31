-- Game-side counters are independent of title requirements and their caps.
CREATE TABLE character_activity (
    character_id integer PRIMARY KEY REFERENCES characters(id) ON DELETE CASCADE,
    kills bigint NOT NULL DEFAULT 0 CHECK(kills>=0),
    spent numeric(30,0) NOT NULL DEFAULT 0 CHECK(spent>=0),
    earned numeric(30,0) NOT NULL DEFAULT 0 CHECK(earned>=0)
);
CREATE TABLE community_tracking (started timestamptz NOT NULL DEFAULT now());
INSERT INTO community_tracking DEFAULT VALUES;
-- Only accept messages while a bot is actively consuming this shard.
CREATE TABLE community_relay (
    server_id integer PRIMARY KEY, active_until timestamptz NOT NULL
);
CREATE TABLE community_outbox (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    server_id integer NOT NULL, created timestamptz NOT NULL DEFAULT now(),
    speaker text, body text NOT NULL
);
DO $$
BEGIN
    IF EXISTS (SELECT FROM pg_roles WHERE rolname = 'rusty_website') THEN
        GRANT SELECT ON character_activity,community_tracking TO rusty_website;
        GRANT SELECT,INSERT,UPDATE ON community_relay TO rusty_website;
        GRANT SELECT,DELETE ON community_outbox TO rusty_website;
    END IF;
END $$;
