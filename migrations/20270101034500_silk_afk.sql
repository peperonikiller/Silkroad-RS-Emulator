ALTER TABLE silk_settings ADD COLUMN afk_minutes integer NOT NULL DEFAULT 5
    CHECK (afk_minutes BETWEEN 0 AND 1440);
ALTER TABLE silk_wallet ADD COLUMN idle boolean NOT NULL DEFAULT false;

-- One sample per account. A second idle character must not mask an active one.
-- Keep the time watermark while paused so delayed tasks cannot backfill idle time.
CREATE FUNCTION silk_online(ids integer[], tick bigint, idle_seconds integer[]) RETURNS void LANGUAGE plpgsql AS $$
DECLARE rate integer; use_premium boolean; timeout_seconds integer;
BEGIN
    SELECT hourly,hourly_premium,afk_minutes*60 INTO rate,use_premium,timeout_seconds
        FROM silk_settings WHERE singleton;
    IF rate=0 THEN RETURN; END IF;
    INSERT INTO silk_wallet(user_id,last_tick,idle)
    SELECT uid,tick,timeout_seconds>0 AND coalesce(min(age),2147483647)>=timeout_seconds
    FROM unnest(ids,idle_seconds) AS session(uid,age) GROUP BY uid ORDER BY uid
    ON CONFLICT DO NOTHING;
    WITH sample AS (
        SELECT uid,timeout_seconds>0 AND coalesce(min(age),2147483647)>=timeout_seconds AS paused
        FROM unnest(ids,idle_seconds) AS session(uid,age) GROUP BY uid
    ), accrued AS (
        SELECT user_id,paused,seconds+CASE WHEN NOT paused AND NOT idle AND tick-last_tick<=5
            THEN (tick-last_tick)::integer ELSE 0 END elapsed
        FROM silk_wallet JOIN sample ON uid=user_id
        WHERE last_tick<tick ORDER BY user_id FOR UPDATE OF silk_wallet
    ), paid AS (
        UPDATE silk_wallet w SET last_tick=tick,idle=a.paused,seconds=a.elapsed%3600,
            normal=w.normal+CASE WHEN use_premium THEN 0 ELSE rate*(a.elapsed/3600) END,
            premium=w.premium+CASE WHEN use_premium THEN rate*(a.elapsed/3600) ELSE 0 END
        FROM accrued a WHERE w.user_id=a.user_id RETURNING w.user_id,a.elapsed
    )
    INSERT INTO silk_journal(actor,account,reason,premium,delta)
    SELECT user_id,user_id,'hour',use_premium,rate FROM paid WHERE elapsed>=3600;
END $$;
REVOKE ALL ON FUNCTION silk_online(integer[],bigint,integer[]) FROM PUBLIC;
