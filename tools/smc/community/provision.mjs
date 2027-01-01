// Run once as the panel's Windows user. Refuse to adopt or rotate an existing role.
import pg from "pg";
import { randomBytes } from "node:crypto";
import { parseEnv } from "node:util";
import { join } from "node:path";
import { readFileSync, writeFileSync, mkdirSync, unlinkSync } from "node:fs";
import { protect } from "./mail.mjs";
import { transaction } from "./accounts.mjs";
const root=process.env.SILKROAD_SMC_ROOT;
const dir=join(process.env.LOCALAPPDATA,"SilkyRoad","SMC");
mkdirSync(dir,{recursive:true});
const target=join(dir,"website-db.protected");
const url=new URL(parseEnv(readFileSync(join(root,".env"),"utf8")).DATABASE_URL);
if(!["localhost","127.0.0.1"].includes(url.hostname))throw Error("Expected local database");
const pool=new pg.Pool({connectionString:url.href,max:1});
const secret=randomBytes(36).toString("hex");
url.username="rusty_website";
url.password=secret;
let wrote=false;
try{
    const encrypted=await protect(url.href);
    if(!encrypted || await protect(encrypted,true)!==url.href)throw Error();
    await transaction(pool,async db=>{
        await db.query("CREATE ROLE rusty_website LOGIN CONNECTION LIMIT 8 PASSWORD '"+secret+"'");
        await db.query(`GRANT USAGE ON SCHEMA public TO rusty_website;
            GRANT SELECT(gm,scale) ON characters TO rusty_website;
            GRANT SELECT,INSERT,UPDATE,DELETE ON news,road_launcher_art,road_launcher_cover TO rusty_website;
            GRANT SELECT,INSERT,DELETE ON road_remember TO rusty_website;
            GRANT USAGE ON SEQUENCE news_id_seq TO rusty_website;
            GRANT SELECT, INSERT(character_id,settings,revision), UPDATE(settings,revision,command,run_session,offline) ON character_hunt TO rusty_website;
            GRANT SELECT(character_type) ON characters TO rusty_website;
            GRANT SELECT(grade,title) ON local_guild_member TO rusty_website;
            GRANT SELECT(id,leader) ON local_alliance TO rusty_website;
            GRANT SELECT(guild_id,alliance_id) ON local_alliance_guild TO rusty_website;
            GRANT SELECT ON local_guild_crest,local_alliance_crest TO rusty_website;
            GRANT SELECT(id,username,email,password,passcode), INSERT(username,email,password),UPDATE(email,password,passcode) ON users TO rusty_website;
            GRANT SELECT,INSERT(user_id,email),UPDATE(verified) ON road_accounts TO rusty_website;
            REVOKE INSERT,UPDATE ON road_topics,road_replies FROM rusty_website;
            GRANT SELECT,INSERT(board,user_id,title,body,staff_character),UPDATE(bumped,locked,hidden) ON road_topics TO rusty_website;
            GRANT SELECT,INSERT(topic_id,user_id,body),UPDATE(hidden) ON road_replies TO rusty_website;
            GRANT SELECT,INSERT,UPDATE ON road_profiles TO rusty_website;
            GRANT SELECT,INSERT,UPDATE,DELETE ON road_mail TO rusty_website;
            GRANT USAGE ON SEQUENCE users_id_seq,road_topics_id_seq,road_replies_id_seq TO rusty_website;
            GRANT SELECT(id,user_id,server_id,charname,race,level,exp,sp,gold,strength,intelligence,stat_points,current_hp,current_mp,last_logout,deletion_end) ON characters TO rusty_website;
            GRANT SELECT(character_id,slot,item_obj_id,upgrade_level) ON character_items TO rusty_website;
            GRANT SELECT(character_id) ON character_pets,character_skills TO rusty_website;
            GRANT SELECT(name,server_id,item_id) ON smc_item_lookup TO rusty_website;
            GRANT SELECT(id,name,level,points,server_id) ON local_guild TO rusty_website;
            GRANT SELECT(guild_id,character_id) ON local_guild_member TO rusty_website;
            GRANT SELECT(server_id,user_id,job) ON user_servers TO rusty_website;
            GRANT SELECT(character_id,server_id,level,exp,alias,rank) ON character_jobs TO rusty_website`);
        await db.query(readFileSync(new URL("./discord.sql",import.meta.url),"utf8"));
        await db.query(readFileSync(new URL("./companion.sql",import.meta.url),"utf8"));
        if((await db.query("SELECT to_regclass('public.silk_wallet') AS wallet")).rows[0].wallet){
            await db.query(readFileSync(new URL("./silk.sql",import.meta.url),"utf8"));
            await db.query(readFileSync(new URL("./lamp.sql",import.meta.url),"utf8"));
            await db.query(readFileSync(new URL("./history.sql",import.meta.url),"utf8"));
            await db.query(readFileSync(new URL("./supporters.sql",import.meta.url),"utf8"));
        }
        await db.query(readFileSync(new URL("./moderation.sql",import.meta.url),"utf8"));
        await db.query(readFileSync(new URL("./bug-status.sql",import.meta.url),"utf8"));
        writeFileSync(target,encrypted,{flag:"wx",mode:0o600});
        wrote=true;
    });
    console.log("Restricted website role created and protected for this Windows user.");
}catch(e){
    if(wrote)unlinkSync(target);
    console.error("Provisioning failed",/^[0-9A-Z]{5}$/.test(e.code)?e.code:"");
    process.exitCode=1;
}finally{await pool.end()}
