-- Preserve existing rates, balances and fractional hours.
ALTER TABLE silk_settings
    ADD COLUMN hourly_premium boolean NOT NULL DEFAULT true,
    ADD COLUMN supporter_monthly integer NOT NULL DEFAULT 0 CHECK(supporter_monthly BETWEEN 0 AND 1000000),
    ADD COLUMN supporter_listing text CHECK(supporter_listing ~ '^[1-9][0-9]{16,19}$');
ALTER TABLE silk_journal DROP CONSTRAINT silk_journal_reason_check,
    ADD CONSTRAINT silk_journal_reason_check CHECK(reason IN ('purchase','grant','hour','rate','supporter_rate','supporter'));

CREATE OR REPLACE FUNCTION silk_online(ids integer[], tick bigint) RETURNS void LANGUAGE plpgsql AS $$
DECLARE rate integer; use_premium boolean;
BEGIN
    SELECT hourly,hourly_premium INTO rate,use_premium FROM silk_settings WHERE singleton;
    IF rate=0 THEN RETURN; END IF;
    INSERT INTO silk_wallet(user_id,last_tick)
    SELECT DISTINCT uid,tick FROM unnest(ids) uid ORDER BY uid
    ON CONFLICT DO NOTHING;
    WITH accrued AS (
        SELECT user_id,seconds+CASE WHEN tick-last_tick<=5 THEN (tick-last_tick)::integer ELSE 0 END elapsed
        FROM silk_wallet WHERE user_id=ANY(ids) AND last_tick<tick ORDER BY user_id FOR UPDATE
    ), paid AS (
        UPDATE silk_wallet w SET last_tick=tick,seconds=a.elapsed%3600,
            normal=w.normal+CASE WHEN use_premium THEN 0 ELSE rate*(a.elapsed/3600) END,
            premium=w.premium+CASE WHEN use_premium THEN rate*(a.elapsed/3600) ELSE 0 END
        FROM accrued a WHERE w.user_id=a.user_id RETURNING w.user_id,a.elapsed
    )
    INSERT INTO silk_journal(actor,account,reason,premium,delta)
    SELECT user_id,user_id,'hour',use_premium,rate FROM paid WHERE elapsed>=3600;
END $$;
