-- Apply after portal schema and the game Silk migration as the schema owner.
-- Website role cannot directly modify the catalog, journal, balances or chest.
CREATE OR REPLACE FUNCTION road_silk(
    who integer, shard integer, op text, request uuid,
    target text, is_premium boolean, units integer, listing integer, expected_ref integer
) RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog, public, pg_temp AS $$
DECLARE recipient integer; offer silk_catalog%ROWTYPE; delivery bigint; change integer;
BEGIN
    IF who IS NULL OR shard IS NULL OR request IS NULL OR units IS NULL OR is_premium IS NULL
        OR NOT EXISTS(SELECT FROM road_accounts WHERE user_id=who)
        THEN RETURN 'invalid'; END IF;
    PERFORM pg_advisory_xact_lock(7716,who);
    IF EXISTS(SELECT FROM silk_journal WHERE actor=who AND request_id=request) THEN RETURN 'duplicate'; END IF;
    IF op='purchase' THEN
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
    ELSIF op IN ('grant','rate') THEN
        IF NOT EXISTS(SELECT FROM road_accounts WHERE user_id=who AND is_admin) THEN RETURN 'denied'; END IF;
        IF units NOT BETWEEN 0 AND 1000000 THEN RETURN 'invalid'; END IF;
        change:=units;
        IF op='rate' THEN
            recipient:=who;
            is_premium:=true;
            UPDATE silk_settings SET hourly=units WHERE singleton;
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

-- Return the account to the server only, so an F10 session can be paired
-- with a separately authenticated website session on that same account.
CREATE OR REPLACE FUNCTION road_game_mall(shard integer, jid integer, ticket text)
RETURNS integer LANGUAGE sql SECURITY DEFINER SET search_path=pg_catalog, public, pg_temp AS $$
    DELETE FROM user_item_mall WHERE server_id=shard AND id=jid
        AND key=ticket AND expiry>now() RETURNING user_id
$$;
REVOKE ALL ON FUNCTION road_game_mall(integer,integer,text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION road_game_mall(integer,integer,text) TO rusty_website;
