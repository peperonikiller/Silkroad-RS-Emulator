-- Apply as database owner after the game migrations and website grants.
CREATE TABLE IF NOT EXISTS road_admin_action (
    id bigserial PRIMARY KEY, logged timestamptz NOT NULL DEFAULT clock_timestamp(),
    shard integer NOT NULL, actor integer, operator_name text NOT NULL,
    kind text NOT NULL, subject text, request uuid,
    CHECK(length(subject)<=128 AND length(kind)<=80)
);
-- Only the game writer supplies this field. NULL means the action came from another channel.
ALTER TABLE road_admin_action ADD COLUMN IF NOT EXISTS gm_review boolean;
CREATE INDEX IF NOT EXISTS road_admin_gm_recent ON road_admin_action(shard,logged DESC) WHERE gm_review IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS road_admin_player_request ON road_admin_action(request) WHERE kind='player';
CREATE INDEX IF NOT EXISTS road_admin_silk_request ON road_admin_action(actor,request) WHERE kind='silk';
-- Only committed game receipts count. An intent alone never appears as a grant.
CREATE OR REPLACE VIEW road_admin_history AS
WITH entries AS (
 SELECT 'p'||p.request_id AS ref,p.created_at AS at_time,p.server_id AS shard,h.operator_name,
    'Character'::text AS kind,coalesce(h.subject,c.charname,'#'||p.character_id) AS subject,
    p.old_gold,p.new_gold,p.old_level,p.new_level,p.old_sp,p.new_sp,p.item_id,
    coalesce(i.name,i.code) AS item,p.quantity,NULL::integer AS silk,NULL::boolean AS gm_review
 FROM smc_player_actions p
 LEFT JOIN road_admin_action h ON h.kind='player' AND p.request_id=h.request AND p.server_id=h.shard AND h.logged<=p.created_at
 LEFT JOIN characters c ON p.character_id=c.id
 LEFT JOIN smc_item_lookup i ON p.server_id=i.server_id AND p.item_id=i.item_id
 UNION ALL
 SELECT 's'||s.id,s.at_time,h.shard,coalesce(h.operator_name,u.username),
    CASE WHEN s.reason='rate' THEN 'Hourly Silk rate' WHEN s.reason='supporter_rate' THEN 'Supporter Silk rate' WHEN s.premium THEN 'Premium Silk' ELSE 'Normal Silk' END,
    CASE WHEN s.reason='rate' THEN CASE WHEN s.premium THEN 'All accounts · Premium Silk' ELSE 'All accounts · Normal Silk' END
             || CASE WHEN h.subject IS NULL THEN '' WHEN h.subject='0' THEN ' · AFK off' ELSE ' · AFK '||h.subject||' min' END
         WHEN s.reason='supporter_rate' THEN 'Premium Silk · '||coalesce(h.subject,'No tier') ELSE coalesce(h.subject,'Account · '||a.username,'#'||s.account) END,
    NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,s.delta,NULL
 FROM silk_journal s
 LEFT JOIN users u ON u.id=s.actor LEFT JOIN users a ON a.id=s.account
 LEFT JOIN road_admin_action h ON h.kind='silk' AND s.actor=h.actor AND h.request=s.request_id
 WHERE s.reason IN ('grant','rate','supporter_rate')
 UNION ALL
 SELECT 'a'||id,logged,shard,operator_name,kind,subject,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,gm_review
 FROM road_admin_action WHERE kind NOT IN ('player','silk')
)
SELECT ref,at_time,shard,operator_name,kind,subject,old_gold,new_gold,old_level,new_level,
 old_sp,new_sp,item_id,item,quantity,silk,
 coalesce(gm_review OR abs(new_gold::numeric-old_gold)>=10000000 OR abs(new_level-old_level)>=10
 OR abs(new_sp::bigint-old_sp)>=10000 OR quantity>=100 OR abs(silk)>=1000 OR kind IN ('Hourly Silk rate','Supporter Silk rate'),false) AS flagged, gm_review IS NOT NULL AS in_game
FROM entries;
REVOKE ALL ON road_admin_action,road_admin_history FROM PUBLIC,rusty_website;
GRANT INSERT (shard,actor,operator_name,kind,subject,request) ON road_admin_action TO rusty_website;
GRANT USAGE ON SEQUENCE road_admin_action_id_seq TO rusty_website;
GRANT SELECT ON road_admin_history TO rusty_website;
CREATE OR REPLACE FUNCTION road_bind_operator(server_no integer, who integer, target_id integer, token uuid)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,public,pg_temp AS $$
BEGIN
    INSERT INTO road_admin_action(shard,actor,operator_name,kind,subject,request)
    SELECT server_no,who,coalesce(u.username,'Local console'),'player',c.charname,token
      FROM characters c LEFT JOIN users u ON u.id=who
      WHERE c.server_id=server_no AND c.id=target_id AND token IS NOT NULL
      AND (who IS NULL OR EXISTS(SELECT FROM road_accounts WHERE user_id=who AND is_admin))
      AND NOT EXISTS(SELECT FROM smc_player_actions WHERE request_id=token)
    ON CONFLICT DO NOTHING;
    RETURN FOUND;
END $$;
REVOKE ALL ON FUNCTION road_bind_operator(integer,integer,integer,uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION road_bind_operator(integer,integer,integer,uuid) TO rusty_website;
