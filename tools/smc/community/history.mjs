import {requireThat} from "./accounts.mjs";

export function adminHistory(pool,shard) {
    async function read(user,query) {
        requireThat(user?.admin===true,"Administrator required.",403);
        const page=Number(query.get("page")||1);
        requireThat(Number.isSafeInteger(page)&&page>0&&page<=100000);
        const {rows}=await pool.query(`SELECT * FROM road_admin_history
            WHERE (shard=$1 OR shard IS NULL) AND (NOT $2 OR flagged) AND (NOT $4 OR in_game)
            ORDER BY at_time DESC,ref DESC LIMIT 51 OFFSET $3`,[shard,query.get("large")==="1",(page-1)*50,query.get("gm")==="1"]);
        return {entries:rows.slice(0,50),more:rows.length>50};
    }
    async function record(user,kind,subject=null) {
        // Never store payloads, credentials or notice text. Only server-selected labels.
        await pool.query(`INSERT INTO road_admin_action(shard,actor,operator_name,kind,subject)
            VALUES($1,$2,$3,$4,$5)`,[shard,user?.id??null,user?.username??"Local console",kind,subject]);
    }
    async function prepare(user,body) {
        requireThat(/^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(body?.request)&&Number.isSafeInteger(body.id));
        // Bind the verified session before dispatch, even if the HTTP reply is lost.
        // Resolve the character on the server and reject replayed request IDs.
        const result=await pool.query(`SELECT road_bind_operator($1,$2,$3,$4) AS ok`,
            [shard,user?.id??null,body.id,body.request]);
        requireThat(result.rows[0].ok,"Refresh the character and try again.",409);
    }
    return {read,record,prepare};
}
