-- Apply after portal schema and the game Silk migration as the schema owner.
-- Website role cannot directly modify the catalog, journal, balances or chest.
CREATE OR REPLACE FUNCTION road_silk(
    who integer, shard integer, op text, request uuid,
    target text, is_premium boolean, units integer, listing integer, expected_ref integer
) RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog, public, pg_temp AS $$
DECLARE recipient integer; offer silk_catalog%ROWTYPE; delivery bigint; change integer;
BEGIN
    IF who IS NULL OR shard IS NULL OR request IS NULL OR units IS NULL OR is_premium IS NULL
        OR (op NOT IN ('f10','f10_convert') AND NOT EXISTS(SELECT FROM road_accounts WHERE user_id=who))
        THEN RETURN 'invalid'; END IF;
    PERFORM pg_advisory_xact_lock(7716,who);
    IF EXISTS(SELECT FROM silk_journal WHERE actor=who AND request_id=request) THEN RETURN 'duplicate'; END IF;
    -- Require a live, redeemed agent ticket even for game-only accounts.
    -- Lock it through delivery so a concurrent revoke cannot split a purchase.
    IF op IN ('f10','f10_convert') THEN
        PERFORM 1 FROM user_item_mall WHERE user_id=who AND server_id=shard
            AND key='live:'||target AND expiry>clock_timestamp() FOR UPDATE;
        IF NOT FOUND THEN RETURN 'expired'; END IF;
        op:=CASE WHEN op='f10_convert' THEN 'convert' ELSE 'purchase' END;
        target:=NULL;
    END IF;
    IF op='convert' THEN
        -- Only the authenticated wallet, only Premium to Normal, always 1:1.
        IF NOT is_premium OR units<=0 OR target IS NOT NULL OR listing IS NOT NULL OR expected_ref IS NOT NULL
            THEN RETURN 'invalid'; END IF;
        UPDATE silk_wallet SET premium=premium-units,normal=normal+units
            WHERE user_id=who AND premium>=units;
        IF NOT FOUND THEN RETURN 'funds'; END IF;
        -- The debit owns the unique (actor, request_id) for both sides.
        INSERT INTO silk_journal(actor,account,reason,premium,delta,request_id)
            VALUES(who,who,op,true,-units,request),(who,who,op,false,units,NULL);
        RETURN 'ok';
    ELSIF op='purchase' THEN
        SELECT * INTO offer FROM silk_catalog WHERE server_id=shard AND package_id=listing FOR SHARE;
        IF NOT FOUND OR offer.price<>units OR offer.premium<>is_premium OR offer.ref_id IS DISTINCT FROM expected_ref
            THEN RETURN 'changed'; END IF;
        recipient:=who;
        change:=-offer.price;
        UPDATE silk_wallet SET normal=normal-CASE WHEN is_premium THEN 0 ELSE offer.price END,
            premium=premium-CASE WHEN is_premium THEN offer.price ELSE 0 END
        WHERE user_id=who AND (CASE WHEN is_premium THEN premium ELSE normal END)>=offer.price;
        IF NOT FOUND THEN RETURN 'funds'; END IF;
        IF (SELECT count(*) FROM account_item_chest WHERE user_id=who AND claimed_at IS NULL)>=100 THEN
            RAISE EXCEPTION 'Item Chest capacity reached' USING ERRCODE='P1001';
        END IF;
        INSERT INTO account_item_chest(user_id,item_ref_id,item_code,amount,source_type)
            VALUES(who,offer.ref_id,offer.code,offer.amount,1) RETURNING id INTO delivery;
    ELSIF op IN ('grant','rate','supporter_rate') THEN
        IF NOT EXISTS(SELECT FROM road_accounts WHERE user_id=who AND is_admin) THEN RETURN 'denied'; END IF;
        IF units NOT BETWEEN 0 AND 1000000 THEN RETURN 'invalid'; END IF;
        change:=units;
        IF op='rate' THEN
            recipient:=who;
            -- Older admin forms omit the timeout. Preserve the configured value.
            IF target IS NOT NULL THEN
                IF target !~ '^[0-9]{1,4}$' THEN RETURN 'invalid'; END IF;
                IF target::integer>1440 THEN RETURN 'invalid'; END IF;
            END IF;
            UPDATE silk_settings SET hourly=units,hourly_premium=is_premium,
                afk_minutes=coalesce(target::integer,afk_minutes) WHERE singleton;
        ELSIF op='supporter_rate' THEN
            IF NOT is_premium OR (target IS NOT NULL AND target !~ '^[1-9][0-9]{16,19}$') THEN RETURN 'invalid'; END IF;
            recipient:=who;
            UPDATE silk_settings SET supporter_monthly=units,supporter_listing=target WHERE singleton;
        ELSE
            IF units=0 THEN RETURN 'invalid'; END IF;
            SELECT user_id INTO recipient FROM characters WHERE server_id=shard
                AND charname=target AND deletion_end IS NULL FOR SHARE;
            IF NOT FOUND THEN RETURN 'missing'; END IF;
            INSERT INTO silk_wallet(user_id,normal,premium)
                VALUES(recipient,CASE WHEN is_premium THEN 0 ELSE units END,CASE WHEN is_premium THEN units ELSE 0 END)
            ON CONFLICT(user_id) DO UPDATE SET normal=silk_wallet.normal+excluded.normal,
                premium=silk_wallet.premium+excluded.premium;
        END IF;
    ELSE RETURN 'invalid';
    END IF;
    INSERT INTO silk_journal(actor,account,reason,premium,delta,request_id,package_id,chest_id)
        VALUES(who,recipient,op,is_premium,change,request,offer.package_id,delivery);
    RETURN 'ok';
END $$;

CREATE OR REPLACE FUNCTION road_redeem_mall(shard integer, jid integer, ticket text)
RETURNS boolean LANGUAGE sql SECURITY DEFINER SET search_path=pg_catalog, public, pg_temp AS $$
    WITH used AS (DELETE FROM user_item_mall WHERE server_id=shard AND id=jid
        AND key=ticket AND expiry>now() RETURNING 1)
    SELECT EXISTS(SELECT FROM used)
$$;
REVOKE ALL ON FUNCTION road_silk(integer,integer,text,uuid,text,boolean,integer,integer,integer),road_redeem_mall(integer,integer,text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION road_silk(integer,integer,text,uuid,text,boolean,integer,integer,integer),road_redeem_mall(integer,integer,text) TO rusty_website;
GRANT SELECT ON silk_catalog,silk_wallet,silk_settings TO rusty_website;

-- Atomically exchange a patched game's short-lived ticket for a server-only
-- reference. Existing 755D tickets have no https: prefix and cannot qualify.
DROP FUNCTION IF EXISTS road_game_mall(integer,integer,text);
CREATE OR REPLACE FUNCTION road_f10_open(shard integer, jid integer, ticket text, handle text)
RETURNS TABLE(account integer, player text)
LANGUAGE sql SECURITY DEFINER SET search_path=pg_catalog, public, pg_temp AS $$
    UPDATE user_item_mall t SET key='live:'||handle
    FROM characters c WHERE t.server_id=shard AND t.id=jid
        AND t.key='https:'||ticket AND t.expiry>clock_timestamp()
        AND handle ~ '^[0-9a-f]{64}$' AND ticket ~ '^[A-Za-z0-9]{30}$'
        AND c.id=t.character_id AND c.user_id=t.user_id AND c.server_id=t.server_id
        AND c.deletion_end IS NULL RETURNING t.user_id,c.charname::text
$$;
CREATE OR REPLACE FUNCTION road_f10_live(shard integer, who integer, handle text)
RETURNS boolean LANGUAGE sql SECURITY DEFINER SET search_path=pg_catalog, public, pg_temp AS $$
    SELECT EXISTS(SELECT FROM user_item_mall WHERE user_id=who AND server_id=shard
        AND key='live:'||handle AND expiry>clock_timestamp())
$$;
REVOKE ALL ON FUNCTION road_f10_open(integer,integer,text,text),road_f10_live(integer,integer,text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION road_f10_open(integer,integer,text,text),road_f10_live(integer,integer,text) TO rusty_website;
