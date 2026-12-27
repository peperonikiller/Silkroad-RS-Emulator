-- A command belongs to a specific connected world session. Saved preferences
-- alone never start a hunt. No passwords or launcher credentials are stored.
CREATE TABLE character_hunt (
    character_id integer PRIMARY KEY REFERENCES characters(id) ON DELETE CASCADE,
    settings jsonb NOT NULL DEFAULT '{}' CHECK (jsonb_typeof(settings)='object' AND octet_length(settings::text)<=8192),
    revision bigint NOT NULL DEFAULT 0,
    run_session text,
    offline boolean NOT NULL DEFAULT false,
    command bigint NOT NULL DEFAULT 0,
    session_key text,
    heartbeat timestamptz,
    status jsonb NOT NULL DEFAULT '{}'
);
DO $$
BEGIN
 IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname='rusty_website') THEN
    GRANT SELECT, INSERT(character_id,settings,revision), UPDATE(settings,revision,command,run_session,offline) ON character_hunt TO rusty_website;
 END IF;
END $$;
