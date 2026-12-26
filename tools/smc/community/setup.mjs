// Run locally with the server root in SILKROAD_SMC_ROOT. Never accept these values from HTTP.
import pg from "pg";
import { readFileSync } from "node:fs";
import { parseEnv } from "node:util";
import { join } from "node:path";
import { email, field, transaction } from "./accounts.mjs";

const connectionString=parseEnv(readFileSync(join(process.env.SILKROAD_SMC_ROOT,".env"),"utf8")).DATABASE_URL;
if(!connectionString)throw Error("Missing database configuration");
const pool=new pg.Pool({connectionString,max:1,connectionTimeoutMillis:5000});
try{
    const owner=JSON.parse(readFileSync(0,"utf8").replace(/^\uFEFF/,""));
    const name=field(owner.character,1,64), address=email(owner.email);
    if(!Number.isInteger(owner.server)||!owner.server)throw Error();
    await transaction(pool,async db=>{
        await db.query(readFileSync(new URL("./schema.sql",import.meta.url),"utf8"));
        if(process.argv.includes("--apply-gold")){
            const cols=await db.query("SELECT 1 FROM information_schema.columns WHERE table_schema=current_schema() AND table_name='smc_player_actions' AND column_name IN ('old_gold','new_gold')");
            if(!cols.rowCount)await db.query(readFileSync(new URL("../../../migrations/20261231143000_console_gold.sql",import.meta.url),"utf8"));
            else if(cols.rowCount!==2)throw Error();
        }
        await db.query("LOCK TABLE users IN SHARE ROW EXCLUSIVE MODE");
        const match=await db.query(`SELECT u.id FROM users u JOIN characters c ON u.id=c.user_id
            WHERE lower(c.charname)=lower($1) AND c.server_id=$2 AND c.deletion_end IS NULL
            AND (coalesce(u.email,'')='' OR lower(u.email)=$3)
            AND NOT EXISTS(SELECT 1 FROM users WHERE id<>u.id AND lower(email)=$3)
            FOR UPDATE OF u,c`,[name,owner.server,address]);
        if(match.rowCount!==1)throw Error();
        const args=[match.rows[0].id,address];
        await db.query("UPDATE users SET email=$2 WHERE id=$1",args);
        const admin=await db.query(`INSERT INTO road_accounts(user_id,email,is_admin) VALUES($1,$2,true)
            ON CONFLICT(user_id) DO UPDATE SET is_admin=true WHERE road_accounts.email=excluded.email`,args);
        if(admin.rowCount!==1)throw Error();
    });
    console.log("Website schema ready. One game account linked with portal administration.");
}catch(e){
    console.error("Setup failed. Check the account, email, server and database schema.",/^[0-9A-Z]{5}$/.test(e.code)?e.code:"");
    process.exitCode=1;
}finally{await pool.end()}
