-- Provisioning covers installations which create the portal after migrations.
DO $$
BEGIN
    IF EXISTS (SELECT FROM pg_roles WHERE rolname = 'rusty_website') THEN
        GRANT SELECT(passcode), UPDATE(passcode) ON users TO rusty_website;
    END IF;
END $$;
