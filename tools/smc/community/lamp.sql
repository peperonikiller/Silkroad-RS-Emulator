-- Install as schema owner after silk.sql. No direct wallet or chest rights for the site.
CREATE TABLE IF NOT EXISTS road_lamp_wallet (
    account integer PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    cleaners integer NOT NULL DEFAULT 0 CHECK (cleaners >= 0)
);
CREATE TABLE IF NOT EXISTS road_lamp_receipt (
    account integer NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    request_id uuid NOT NULL, shard integer NOT NULL, created timestamptz NOT NULL DEFAULT now(),
    room text, prize text, chest_id bigint, roll integer CHECK (roll BETWEEN 1 AND 100),
    PRIMARY KEY(account, request_id)
);
-- One authoritative pool for both display and payout. Resolve the shard's Media codes before charging.
CREATE OR REPLACE FUNCTION road_lamp_pool(shard integer)
RETURNS TABLE(room text, chance integer, ref integer, code text, title text)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path=pg_catalog,public,pg_temp AS $$
    SELECT p.room,p.chance,i.item_id,i.code,i.name
    FROM (VALUES ('Weapon',1,'ITEM_ETC_COUPON_WEAPON_12_B'),
                 ('Armor',1,'ITEM_ETC_COUPON_ARMOR_12_B'),
                 ('Shield',1,'ITEM_ETC_COUPON_SHIELD_12_B'),
                 ('Accessory',1,'ITEM_ETC_COUPON_ACCESSARY_12_B'),
                 (NULL,9,'ITEM_ETC_COUPON_ENHANCER_12'),
                 (NULL,45,'ITEM_PRE_MALL_HP_INC_1000_POTION'),
                 (NULL,45,'ITEM_PRE_MALL_MP_INC_1000_POTION')) p(room,chance,code)
    JOIN smc_item_lookup i ON i.server_id=shard AND i.code=p.code AND i.item_id>0
$$;

CREATE OR REPLACE FUNCTION road_lamp(who integer, shard integer, request uuid, action text, choice text)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,public,pg_temp AS $$
DECLARE
    reward record;
    delivery bigint;
    ticket integer;
    prize_name text;
BEGIN
    IF request IS NULL OR shard IS NULL OR NOT EXISTS (SELECT FROM road_accounts WHERE user_id=who)
       THEN RETURN 'invalid'; END IF;
    PERFORM pg_advisory_xact_lock(7716,who);
    IF EXISTS(SELECT FROM road_lamp_receipt r WHERE r.account=who AND r.request_id=request)
       OR EXISTS(SELECT FROM silk_journal WHERE actor=who AND request_id=request)
       THEN RETURN 'duplicate'; END IF;
    IF action='buy' AND choice IS NULL THEN
        IF (SELECT count(DISTINCT code) FROM road_lamp_pool(shard))<>7
           OR (SELECT count(*) FROM road_lamp_pool(shard))<>7 THEN RETURN 'offline'; END IF;
        UPDATE silk_wallet SET premium=premium-10 WHERE user_id=who AND premium>=10;
        IF NOT FOUND THEN RETURN 'funds'; END IF;
        INSERT INTO road_lamp_wallet(account,cleaners) VALUES(who,1)
          ON CONFLICT(account) DO UPDATE SET cleaners=road_lamp_wallet.cleaners+1;
        INSERT INTO silk_journal(actor,account,reason,premium,delta,request_id)
          VALUES(who,who,'purchase',true,-10,request);
    ELSIF action='draw' AND choice IS NOT NULL THEN
        -- UUID v4's first byte is random. Reject the tail for exactly two values per percentile.
        LOOP
            ticket:=get_byte(uuid_send(gen_random_uuid()),0);
            EXIT WHEN ticket<200;
        END LOOP;
        ticket:=ticket%100+1;
        SELECT * INTO reward FROM (
            SELECT p.*,sum(chance) OVER(ORDER BY code ROWS UNBOUNDED PRECEDING) AS ceiling,
                   sum(chance) OVER() AS total,count(*) OVER() AS entries
            FROM road_lamp_pool(shard) p WHERE p.room=choice OR p.room IS NULL
        ) chances WHERE total=100 AND entries=4 AND ticket BETWEEN ceiling-chance+1 AND ceiling;
        IF NOT FOUND THEN RETURN 'offline'; END IF;
        IF (SELECT count(*) FROM account_item_chest WHERE user_id=who AND claimed_at IS NULL)>=100
           THEN RETURN 'full'; END IF;
        UPDATE road_lamp_wallet SET cleaners=cleaners-1 WHERE account=who AND cleaners>=1;
        IF NOT FOUND THEN RETURN 'empty'; END IF;
        INSERT INTO account_item_chest(user_id,item_ref_id,item_code,amount,source_type)
          VALUES(who,reward.ref,reward.code,1,2) RETURNING id INTO delivery;
        prize_name:=reward.title;
    ELSE RETURN 'invalid';
    END IF;
    INSERT INTO road_lamp_receipt(account,request_id,shard,room,prize,chest_id,roll)
      VALUES(who,request,shard,choice,prize_name,delivery,ticket);
    RETURN 'ok';
END $$;
REVOKE ALL ON FUNCTION road_lamp(integer,integer,uuid,text,text),road_lamp_pool(integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION road_lamp(integer,integer,uuid,text,text),road_lamp_pool(integer) TO rusty_website;
GRANT SELECT ON road_lamp_wallet,road_lamp_receipt TO rusty_website;
