-- Whole Silk only. The chest and wallet are account-wide, just like the client.
CREATE TABLE silk_wallet (
    user_id integer PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    normal integer NOT NULL DEFAULT 0 CHECK(normal >= 0),
    premium integer NOT NULL DEFAULT 0 CHECK(premium >= 0),
    seconds integer NOT NULL DEFAULT 0 CHECK(seconds BETWEEN 0 AND 3599),
    last_tick bigint NOT NULL DEFAULT 0
);
CREATE TABLE silk_settings (
    singleton boolean PRIMARY KEY DEFAULT true CHECK(singleton),
    hourly integer NOT NULL DEFAULT 0 CHECK(hourly BETWEEN 0 AND 1000000)
);
INSERT INTO silk_settings DEFAULT VALUES;
CREATE TABLE silk_catalog (
    server_id integer NOT NULL REFERENCES servers(id),
    package_id integer NOT NULL,
    tab text NOT NULL,
    title text NOT NULL,
    code text NOT NULL,
    ref_id integer NOT NULL CHECK(ref_id>0),
    amount integer NOT NULL CHECK(amount BETWEEN 1 AND 32767),
    premium boolean NOT NULL,
    price integer NOT NULL CHECK(price>0),
    PRIMARY KEY(server_id,package_id)
);
CREATE TABLE silk_journal (
    id bigserial PRIMARY KEY,
    at_time timestamptz NOT NULL DEFAULT now(),
    actor integer NOT NULL,
    account integer NOT NULL,
    reason text NOT NULL CHECK(reason IN ('purchase','grant','hour','rate')),
    premium boolean NOT NULL,
    delta integer NOT NULL,
    request_id uuid,
    package_id integer,
    chest_id bigint,
    UNIQUE(actor,request_id)
);
CREATE INDEX silk_history ON silk_journal(account,at_time DESC);

-- Sample UTC seconds once per account. Adjacent in-world samples only, no
-- backfill across process outages, no double credit from concurrent agents.
CREATE FUNCTION silk_online(ids integer[], tick bigint) RETURNS void LANGUAGE plpgsql AS $$
DECLARE rate integer;
BEGIN
    SELECT hourly INTO rate FROM silk_settings WHERE singleton;
    IF rate=0 THEN RETURN; END IF;
    INSERT INTO silk_wallet(user_id,last_tick)
    SELECT DISTINCT uid,tick FROM unnest(ids) uid ORDER BY uid
    ON CONFLICT DO NOTHING;
    WITH accrued AS (
        SELECT user_id,seconds+CASE WHEN tick-last_tick<=5 THEN (tick-last_tick)::integer ELSE 0 END elapsed
        FROM silk_wallet WHERE user_id=ANY(ids) AND last_tick<tick ORDER BY user_id FOR UPDATE
    ), paid AS (
        UPDATE silk_wallet w SET last_tick=tick,seconds=a.elapsed%3600,
            premium=w.premium+rate*(a.elapsed/3600)
        FROM accrued a WHERE w.user_id=a.user_id RETURNING w.user_id,a.elapsed
    )
    INSERT INTO silk_journal(actor,account,reason,premium,delta)
    SELECT user_id,user_id,'hour',true,rate FROM paid WHERE elapsed>=3600;
END $$;
REVOKE ALL ON FUNCTION silk_online(integer[],bigint) FROM PUBLIC;
