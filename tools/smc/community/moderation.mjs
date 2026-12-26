import {field, requireThat, transaction} from "./accounts.mjs";
import {adminHistory} from "./history.mjs";

const lifetime="interval '72 hours'";
export const purgeExpired=pool=>pool.query("SELECT public.road_empty_expired_trash()");

export function schedulePurge(pool) {
    const sweep=()=>purgeExpired(pool).catch(()=>console.error("Forum trash cleanup failed. Will retry in one minute."));
    const timer=setInterval(sweep,60000);
    timer.unref();
    sweep();
    return ()=>clearInterval(timer);
}

function admin(u){requireThat(u?.admin===true,"Administrator required.",403)}
const conflict="This post changed or expired. Refresh and try again.";

// Hidden remains the common visibility filter for home, launcher, topic,
// profile, and reply queries. Never include a removed parent in public views.
export async function library(pool,u,query,offset){
    admin(u);
    const bin=query.get("bin");
    requireThat(bin==="archive"||bin==="trash");
    const trash=bin==="trash";
    const {rows}=await pool.query(`WITH items AS (
        SELECT 'topic' AS kind,t.id,t.id topic,t.board,t.title,t.body,t.revision,t.archived_at,t.trashed_at,
          t.user_id,t.created,false parent_hidden,
          (SELECT count(*) FROM road_replies r WHERE r.topic_id=t.id AND NOT r.hidden)::int replies
        FROM road_topics t WHERE t.hidden
        UNION ALL
        SELECT 'reply',r.id,t.id,t.board,t.title,r.body,r.revision,r.archived_at,r.trashed_at,
          r.user_id,r.created,t.hidden,0
        FROM road_replies r JOIN road_topics t ON t.id=r.topic_id
        WHERE r.hidden AND t.trashed_at IS NULL
    )
    SELECT i.kind,i.id,i.topic,i.board,i.title,i.body,i.revision,i.archived_at,i.created,i.parent_hidden,i.replies,
           i.trashed_at+${lifetime} AS expires,coalesce('Traveler '||left(a.handle,8),'Former traveler') AS author
    FROM items i LEFT JOIN road_accounts a ON a.user_id=i.user_id
    WHERE ${trash?"i.trashed_at > now()-"+lifetime:"i.trashed_at IS NULL AND i.archived_at IS NOT NULL"}
    ORDER BY ${trash?"i.trashed_at":"i.archived_at"} DESC,i.kind,i.id DESC LIMIT 21 OFFSET $1`,[offset]);
    return rows;
}

export async function moderate(pool,server,u,b){
    admin(u);
    // The old UI's Hide actions retain content without scheduling deletion.
    const kind=b.action==="remove"?"reply":b.kind??"topic";
    const action=["remove","hide"].includes(b.action)?"archive":b.action;
    const topic=kind==="topic";
    requireThat((topic||kind==="reply")&&Number.isSafeInteger(b.id)&&b.id>0&&b.id<=2147483647);
    const table=topic?"road_topics":"road_replies";
    return transaction(pool,async db=>{
        // Always acquire the parent lock first, including when a reply and
        // its parent are being removed at the same time.
        const {rows:[parent]}=await db.query(`SELECT id,board,hidden,trashed_at,bug_status FROM road_topics WHERE id=${topic?"$1":"(SELECT topic_id FROM road_replies WHERE id=$1)"} FOR UPDATE`,[b.id]);
        requireThat(parent,"Post unavailable.",404);
        requireThat(topic||!parent.trashed_at,"Restore the topic first.",409);
        const {rows:[row]}=await db.query(`SELECT revision,hidden,archived_at,trashed_at,
           trashed_at <= clock_timestamp()-${lifetime} expired FROM ${table} WHERE id=$1 FOR UPDATE`,[b.id]);
        requireThat(row&&!row.expired,"Post unavailable.",404);
        if(b.revision!==undefined||action==="edit"||action==="status")requireThat(row.revision===b.revision,conflict,409);
        let set;
        const args=[b.id];
        switch(action){
            case "status":
                requireThat(topic&&parent.board==="bugs"&&!row.hidden,conflict,409);
                requireThat(["Open","In Progress","Fixed","Closed"].includes(b.status));
                if(b.status===(parent.bug_status??"Open"))return {ok:true};
                args.push(b.status);
                set="bug_status=$2";
                break;
            case "edit":
                requireThat(!row.hidden&& !parent.hidden,conflict,409);
                if(topic&&parent.board==="news"){
                    const gm=await db.query("SELECT 1 FROM characters WHERE server_id=$1 AND user_id=$2 AND gm AND deletion_end IS NULL",[server,u.id]);
                    requireThat(gm.rowCount,"A GM character is required to publish news.",403);
                }
                args.push(field(b.body,1,4000));
                set="body=$2,edited_at=now()";
                if(topic){args.push(field(b.title,3,96));set+=",title=$3"}
                break;
            case "archive":
                requireThat(!row.hidden&&!parent.hidden,conflict,409);
                set="hidden=true,archived_at=now()";
                break;
            case "trash":
                requireThat(!row.trashed_at,conflict,409);
                set="hidden=true,trashed_at=clock_timestamp()";
                break;
            case "restore":
                requireThat(row.hidden,conflict,409);
                set=row.trashed_at?"hidden=(archived_at IS NOT NULL),trashed_at=NULL":"hidden=false,archived_at=NULL";
                break;
            case "lock": case "unlock": case "pin": case "unpin":
                requireThat(topic&&!row.hidden,conflict,409);
                set=({lock:"locked=true",unlock:"locked=false",pin:"pinned=true",unpin:"pinned=false"})[action];
                break;
            default: requireThat(false);
        }
        await db.query(`UPDATE ${table} SET ${set},revision=revision+1 WHERE id=$1`,args);
        const event=action==="status"?"Bug status · "+(parent.bug_status??"Open")+" → "+b.status:"Moderation · "+action;
        await adminHistory(db,server).record(u,event,
            topic?"Topic #"+b.id:"Reply #"+b.id+" · Topic #"+parent.id);
        return {ok:true};
    });
}
