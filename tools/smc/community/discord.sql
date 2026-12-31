CREATE TABLE IF NOT EXISTS road_discord (
    user_id integer PRIMARY KEY REFERENCES road_accounts(user_id) ON DELETE CASCADE,
    discord_id text NOT NULL UNIQUE CHECK(discord_id ~ '^[1-9][0-9]{16,19}$'),
    linked_at timestamptz NOT NULL DEFAULT now()
);
GRANT SELECT,INSERT,DELETE ON road_discord TO rusty_website;
GRANT SELECT ON character_activity,community_tracking TO rusty_website;
GRANT SELECT,INSERT,UPDATE ON community_relay TO rusty_website;
GRANT SELECT,DELETE ON community_outbox TO rusty_website;
