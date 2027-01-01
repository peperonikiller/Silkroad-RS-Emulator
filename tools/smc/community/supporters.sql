-- Apply after discord.sql and the Silk rewards migration. The receipt is
-- independent of road_discord so unlinking never resets a monthly payout.
CREATE TABLE IF NOT EXISTS road_supporter_credit (
    period date NOT NULL, discord_hash bytea NOT NULL, account integer NOT NULL,
    units integer NOT NULL CHECK(units BETWEEN 1 AND 1000000),
    credited_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY(period,discord_hash), UNIQUE(period,account)
);
REVOKE ALL ON road_supporter_credit FROM PUBLIC,rusty_website;
GRANT SELECT ON road_supporter_credit TO rusty_website;

CREATE OR REPLACE FUNCTION road_credit_supporters(listing text, members text[], observed timestamptz)
RETURNS integer LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,public,pg_temp AS $$
DECLARE
    month_start date:=date_trunc('month',now() AT TIME ZONE 'UTC')::date;
    amount integer; person record; paid integer:=0;
BEGIN
    -- Never use last month's snapshot, a disabled tier or a stale scan.
    IF observed IS NULL OR observed < now()-interval '2 minutes' OR observed > now()+interval '5 seconds'
        OR (observed AT TIME ZONE 'UTC')::date < month_start THEN RETURN 0; END IF;
    SELECT supporter_monthly INTO amount FROM silk_settings
        WHERE singleton AND supporter_listing=listing FOR SHARE;
    IF NOT FOUND OR amount=0 THEN RETURN 0; END IF;
    DELETE FROM road_supporter_credit WHERE period<month_start;
    FOR person IN
        SELECT d.user_id,sha256(convert_to(d.discord_id,'UTF8')) AS digest
        FROM road_discord d JOIN road_accounts a USING(user_id)
        JOIN users u ON u.id=d.user_id AND lower(u.email)=a.email
        WHERE d.discord_id=ANY(members) ORDER BY d.user_id FOR SHARE OF d,a,u
    LOOP
        BEGIN
            INSERT INTO road_supporter_credit(period,discord_hash,account,units)
                VALUES(month_start,person.digest,person.user_id,amount) ON CONFLICT DO NOTHING;
            IF NOT FOUND THEN CONTINUE; END IF;
            INSERT INTO silk_wallet(user_id,premium) VALUES(person.user_id,amount)
                ON CONFLICT(user_id) DO UPDATE SET premium=silk_wallet.premium+excluded.premium;
            INSERT INTO silk_journal(actor,account,reason,premium,delta)
                VALUES(person.user_id,person.user_id,'supporter',true,amount);
            paid:=paid+1;
        EXCEPTION WHEN numeric_value_out_of_range THEN
            -- Roll back that receipt and retry on the next scan after spending.
            CONTINUE;
        END;
    END LOOP;
    RETURN paid;
END $$;
REVOKE ALL ON FUNCTION road_credit_supporters(text,text[],timestamptz) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION road_credit_supporters(text,text[],timestamptz) TO rusty_website;
