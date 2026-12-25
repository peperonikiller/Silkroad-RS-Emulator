-- Deliver still-claimable monthly gifts before the five new events replace
-- their buttons. Match the old schedule exactly, leaving expired gifts alone.
WITH legacy(day_number, code, quantity) AS (
    VALUES (1, 'ITEM_ETC_HP_POTION_02', 50),
           (3, 'ITEM_ETC_MP_POTION_02', 50),
           (5, 'ITEM_ETC_ARCHEMY_POTION_SPEED_11', 10),
           (7, 'ITEM_ETC_SCROLL_RETURN_03', 20),
           (14, 'ITEM_MALL_REVERSE_RETURN_SCROLL', 5),
           (21, 'ITEM_MALL_REPAIR_HAMMER', 5),
           (28, 'ITEM_MALL_SKILLPOINT_SCROLL', 2)
), earned AS (
    UPDATE account_attendance_gifts AS g SET claimed_at = NOW()
    FROM legacy AS l
    WHERE g.claimed_at IS NULL AND g.day_number = l.day_number
      AND g.item_code = l.code AND g.amount = l.quantity
      AND g.earned_on BETWEEN date_trunc('month', NOW() AT TIME ZONE 'UTC')::date
                          AND (NOW() AT TIME ZONE 'UTC')::date
    RETURNING g.user_id, g.item_ref_id, g.item_code, g.amount
)
INSERT INTO account_item_chest (user_id, item_ref_id, item_code, amount, source_type)
SELECT user_id, item_ref_id, item_code, amount, 3 FROM earned;
