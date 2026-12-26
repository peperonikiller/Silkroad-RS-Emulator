CREATE TABLE IF NOT EXISTS road_remember (
    token_digest text PRIMARY KEY,
    account integer NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    password_digest text NOT NULL,
    expires timestamptz NOT NULL
);
CREATE INDEX IF NOT EXISTS road_remember_user ON road_remember(account);
CREATE TABLE IF NOT EXISTS road_launcher_cover (
    singleton boolean PRIMARY KEY DEFAULT true CHECK(singleton),
    png bytea NOT NULL CHECK(octet_length(png) BETWEEN 16 AND 520000)
);
ALTER TABLE silk_catalog ADD COLUMN IF NOT EXISTS tooltip text NOT NULL DEFAULT '';
ALTER TABLE silk_catalog ADD COLUMN IF NOT EXISTS icon_png text NOT NULL DEFAULT '';
DO $$
BEGIN
    IF EXISTS(SELECT FROM pg_roles WHERE rolname='rusty_website') THEN
        GRANT SELECT, INSERT, DELETE ON road_remember TO rusty_website;
        GRANT SELECT, INSERT, UPDATE, DELETE ON road_launcher_cover TO rusty_website;
    END IF;
END $$;
