-- Existing website role only. Apply with schema.sql as the game database owner.
GRANT SELECT(passcode), UPDATE(passcode) ON users TO rusty_website;
GRANT SELECT(character_type) ON characters TO rusty_website;
GRANT SELECT(server_id,user_id,job) ON user_servers TO rusty_website;
GRANT SELECT(character_id,server_id,level,exp,alias,rank) ON character_jobs TO rusty_website;
GRANT SELECT(grade,title) ON local_guild_member TO rusty_website;
GRANT SELECT(id,leader) ON local_alliance TO rusty_website;
GRANT SELECT(guild_id,alliance_id) ON local_alliance_guild TO rusty_website;
GRANT SELECT ON local_guild_crest,local_alliance_crest TO rusty_website;
REVOKE INSERT,UPDATE ON road_topics,road_replies FROM rusty_website;
GRANT SELECT,INSERT(board,user_id,title,body),UPDATE(bumped,locked,hidden) ON road_topics TO rusty_website;
GRANT SELECT,INSERT(topic_id,user_id,body),UPDATE(hidden) ON road_replies TO rusty_website;
GRANT SELECT(gm,scale) ON characters TO rusty_website;
GRANT INSERT(staff_character) ON road_topics TO rusty_website;
GRANT SELECT,INSERT,UPDATE,DELETE ON news,road_launcher_art TO rusty_website;
GRANT USAGE ON SEQUENCE news_id_seq TO rusty_website;
