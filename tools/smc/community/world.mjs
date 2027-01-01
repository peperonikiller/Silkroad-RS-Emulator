import {library, moderate} from "./moderation.mjs";
import { requireThat,field,transaction } from "./accounts.mjs";
function id(v){requireThat(Number.isSafeInteger(v)&&v>0&&v<=2147483647);return v}
const boards=["general","parties","trading","help","bugs"];
// The agent report also carries private operational details for administrators.
function publicReport(raw) {
    const pick=(row,keys)=>Object.fromEntries(keys.map(key=>[key,row[key]]));
    const rows=(list,keys)=>Array.isArray(list)?list.filter(row=>row&&typeof row==="object").map(row=>pick(row,keys)):[];
    const season=raw.seasonal, c=raw.carnival;
    const seasonal=season?{
        ...pick(season,["snowflakeGoal","goalPerCharacter","level","flakes","goal","until","clears","bosses","percent","minutes","boxes","word"]),
        events:rows(season.events,["name","key","start","end","active","chance","gap"])
    }:null;
    const carnival=c && Array.isArray(c.chances) && Array.isArray(c.gifts)?{
        ...pick(c,["active","daily","claims","gap","rubber","season","points","chances"]),
        windows:rows(c.windows,["start","end"]),
        gifts:c.gifts.map(tier=>rows(tier,["gold","item","amount","chance"]))
    }:null;
    return {sampled:raw.sampled,clock:raw.clock,seasonal,carnival,
        jobs:Array.isArray(raw.jobs)?rows(raw.jobs,["job","accounts","characters","highest","average"]):null,
        parties:rows(raw.parties,["id","min","max","size","limit"]),
        uniques:rows(raw.uniques,["id","name","level","alive","remaining","killer","defeated"])};
}
export function world(pool,server,observe,agent) {
    const all=async(sql,args=[]) => (await pool.query(sql,args)).rows;
    const cached=new Map();
    async function cache(key,build){
        const prev=cached.get(key);
        if(prev && prev.until>Date.now())return prev.value;
        const value=build().catch(e=>{cached.delete(key);throw e});
        cached.set(key,{value,until:Date.now()+15000});return value;
    }
    // Bounded, anonymous samples since this portal process started.
    const samples=[];
    function sample(status){
        const minute=Math.floor(status?.checked/60000);
        if(!Number.isFinite(minute)||Date.now()-status.checked>30000)return;
        const rpc=status.rpc;
        const online=status.agent&&status.gateway&&status.database&&rpc?.healthy&&rpc.accepting;
        const point={time:minute*60000,count:online?rpc.sessions:null};
        if(samples.at(-1)?.time===point.time)samples.pop();
        samples.push(point);
        while(samples.length>60)samples.shift();
    }
    async function stats(){
        const now=await observe().catch(()=>null);
        const rpc=now?.rpc,online=!!(now?.agent && now.gateway && now.database && rpc?.healthy && rpc.accepting && Date.now()-now.checked<30000);
        const counts=await cache("counts",async()=>{
            const [row]=await all(`SELECT count(*)::int characters, count(*) FILTER (WHERE race::text='chinese')::int chinese,
               count(*) FILTER (WHERE race::text='european')::int european,
               count(*) FILTER (WHERE last_logout > now()-interval '7 days')::int recent,
               count(*) FILTER (WHERE level BETWEEN 1 AND 29)::int starting,
               count(*) FILTER (WHERE level BETWEEN 30 AND 59)::int growing,
               count(*) FILTER (WHERE level BETWEEN 60 AND 89)::int advanced,
               count(*) FILTER (WHERE level>=90)::int veteran,
               coalesce(round(avg(level),1),0)::float8 average, max(level)::int highest,
               (SELECT count(*)::int FROM local_guild_member m JOIN local_guild g ON g.id=m.guild_id WHERE g.server_id=$1) members,
               (SELECT count(*)::int FROM local_guild WHERE server_id=$1) guilds
               FROM characters WHERE server_id=$1 AND deletion_end IS NULL`,[server]);
            return row
        }).catch(()=>({}));
        const w=rpc?.world||{};
        return {...counts,online,players:online?rpc.sessions:null,cap:w.max_level,regions:w.loaded_regions,xp:w.exp_rate,sp:w.sp_rate,loot:w.loot_rate,quests:w.quests?.normal?.available};
    }
    // Named characters are the public identity. Never return an account ID, email or login.
    const member = `LEFT JOIN local_guild_member m ON m.character_id=c.id
          LEFT JOIN local_guild g ON g.id=m.guild_id AND g.server_id=c.server_id`;
    const crests = `LEFT JOIN local_guild_crest gc ON gc.guild_id=g.id
          LEFT JOIN local_alliance_guild ag ON ag.guild_id=g.id
          LEFT JOIN local_alliance_crest ac ON ac.alliance_id=ag.alliance_id`;
    const badge = `g.id guild_id,g.name guild,gc.number crest,ac.number union_crest`;
    const profile = `LEFT JOIN road_profiles p ON p.character_id=c.id AND p.user_id=c.user_id`;
    const gm = async u=>u && (await all(`SELECT id FROM characters WHERE user_id=$1 AND server_id=$2
        AND deletion_end IS NULL AND gm ORDER BY level DESC,exp DESC,id LIMIT 1`,[u.id,server]))[0]?.id;
    const display = `c.id AS "character",c.charname AS name,c.character_type model,c.level,c.race,p.motto,m.title AS grant_name,
      CASE WHEN c.strength>c.intelligence*1.15 THEN 'STR' WHEN c.intelligence>c.strength*1.15 THEN 'INT' ELSE 'Hybrid' END AS build,${badge}`;
    const order = "c.level DESC,c.exp DESC,c.last_logout DESC NULLS LAST,c.id";
    async function ranks(kind){
        if(kind==="hunters"||kind==="thieves"){
            // Keep job aliases separate from character profiles, portraits and guilds.
            return cache(kind,()=>all(`SELECT j.alias,j.level AS rank_level,j.rank AS promotion,j.exp::text AS progress
                FROM character_jobs j JOIN characters c ON c.id=j.character_id AND c.server_id=j.server_id
                JOIN user_servers s ON s.user_id=c.user_id AND s.server_id=c.server_id
                ${profile}
                WHERE j.server_id=$1 AND s.job=$2 AND c.deletion_end IS NULL AND coalesce(p.listed,true)
                ORDER BY j.level DESC,j.exp DESC,j.alias LIMIT 50`,[server,kind==="hunters"?1:2]));
        }
        requireThat(["level","jobs","guilds"].includes(kind));
        return cache(kind,()=>kind==="guilds"?all(`SELECT ${badge},g.level,g.points,
           (SELECT count(*) FROM local_guild_member WHERE guild_id=g.id)::int members
           FROM local_guild g ${crests} WHERE g.server_id=$1
           ORDER BY g.level DESC,g.points DESC,g.id LIMIT 50`,[server]):
            all(`SELECT ${display},${kind==="jobs"?"j.level":"c.level"} rank_level
            FROM characters c ${kind==="jobs"?"JOIN character_jobs j ON j.character_id=c.id AND j.server_id=c.server_id":""}
            ${profile} ${member} ${crests}
            WHERE c.server_id=$1 AND c.deletion_end IS NULL AND coalesce(p.listed,true)
            ORDER BY ${kind==="jobs"?"j.level DESC,j.exp DESC,c.id":order} LIMIT 50`,[server]));
    }
    const byline=(a)=>`LEFT JOIN road_accounts account ON account.user_id=${a}.user_id
        LEFT JOIN LATERAL (SELECT ${display} FROM characters c ${profile} ${member} ${crests}
           WHERE c.user_id=${a}.user_id AND c.server_id=$1 AND c.deletion_end IS NULL
             AND ${a==="t"?"CASE WHEN t.staff_character IS NOT NULL THEN c.id=t.staff_character ELSE coalesce(p.listed,true) END":"coalesce(p.listed,true)"}
           ORDER BY ${order} LIMIT 1) author ON TRUE`;
    const publicName="coalesce(author.name, 'Traveler '||left(account.handle,8),'Former traveler')";
    const identity=`author.*,${publicName} AS author`;
    const bugStatus="CASE WHEN t.board='bugs' THEN coalesce(t.bug_status,'Open') END AS bug_status";
    async function topics(board,offset,admin=false,query=new URLSearchParams()){
        const search=(query.get("search")||"").trim().slice(0,80);
        const sort=query.get("sort");
        const ids=(query.get("saved")||"").split(",").slice(0,80).map(Number).filter(n=>Number.isSafeInteger(n)&&n>0&&n<=2147483647);
        const ordering=sort==="popular"?"replies DESC":sort==="new"?"t.created DESC":"CASE WHEN t.board='news' THEN t.created ELSE t.bumped END DESC";
        requireThat(boards.includes(board)||board==="all"||board==="news"||board==="staff"&&admin,"Board unavailable.",404);
        // Search visible text and the same public attribution shown in the thread.
        // Skip the reply lookup entirely for normal browsing and title searches.
        const scope=query.get("scope");
        const titles=scope==="title",authors=scope==="author",posts=scope==="posts";
        const matches=expr=>`strpos(lower(${expr}),lower($4))>0`;
        const topicMatch=[!posts&&!authors&&matches("t.title"),!titles&&!authors&&matches("t.body"),
            !titles&&!posts&&matches(publicName)].filter(Boolean).join(" OR ");
        const lookup=search&&!titles;
        const replyMatch=authors?matches(publicName):posts?matches("r.body"):matches("r.body")+" OR "+matches(publicName);
        const hit=lookup?`LEFT JOIN LATERAL (
            SELECT r.id,r.body,${posts?"NULL::text":publicName} AS writer,
                (SELECT count(*)::int/20 FROM road_replies prior WHERE prior.topic_id=t.id
                    AND NOT prior.hidden AND prior.id<r.id) AS page
            FROM road_replies r ${posts?"":byline("r")}
            WHERE r.topic_id=t.id AND NOT r.hidden AND NOT opening.matched
                AND (${replyMatch})
            ORDER BY r.id LIMIT 1
        ) hit ON TRUE`:"";
        const extra=lookup?`hit.id AS match_reply,hit.page AS match_page,hit.writer AS match_author,
            CASE WHEN ${matches("coalesce(hit.body,t.body)")} THEN
                substring(coalesce(hit.body,t.body) FROM greatest(1,strpos(lower(coalesce(hit.body,t.body)),lower($4))-55) FOR 190)
            END AS match_text,`:"";
        return all(`SELECT t.id,t.title,t.board,t.created,t.pinned,t.bumped,t.locked,${bugStatus},${identity},${extra}
          CASE WHEN t.board='news' THEN left(t.body,400) END excerpt,
          (SELECT count(*) FROM road_replies r WHERE r.topic_id=t.id AND NOT r.hidden)::int replies
          FROM road_topics t ${byline("t")} CROSS JOIN LATERAL (SELECT (${topicMatch}) AS matched) opening ${hit} WHERE NOT t.hidden AND
          (t.board=$2 OR ($2='all' AND t.board NOT IN ('staff','news')))
          AND ($4='' OR opening.matched ${lookup?'OR hit.id IS NOT NULL':''})
          AND ($5::int[] IS NULL OR t.id=ANY($5))
          AND ($7::text IS NULL OR coalesce(t.bug_status,'Open')=$7)
          AND (NOT $6 OR (NOT t.locked AND NOT EXISTS(SELECT 1 FROM road_replies r WHERE r.topic_id=t.id AND NOT r.hidden)))
          ORDER BY t.pinned DESC,${ordering},t.id DESC LIMIT 21 OFFSET $3`,[server,board,offset,search,query.has("saved")?ids:null,sort==="unanswered",board==="bugs"&&query.get("status")||null]);
    }
    async function read(path,u,query){
        const offset=Number(query.get("page")||0)*20;
        requireThat(Number.isInteger(offset)&&offset>=0&&offset<=100000);
        if(path==="publisher")return !!await gm(u);
        if(path==="launcher")return (await topics("news",0)).slice(0,3).map(({title,id,excerpt})=>({title,id,excerpt}));
        if(path==="home")return {stats:await stats(),ranks:(await ranks("level")).slice(0,5),topics:(await topics("all",0)).slice(0,4),news:(await topics("news",0)).slice(0,3)};
        if(path==="stats")return stats();
        if(path==="world"){
            const s=await stats();
            const report=s.online?await cache("report",async()=>{
                const [code,data]=await agent.call("world-report",{});
                if(code!==200||!Array.isArray(data?.uniques))throw Error("Unavailable");
                return publicReport(data);
            }).catch(()=>null):null;
            const now=Date.now();
            return {stats:s,now,samples,report:report&&Math.abs(now-report.sampled)<30000?report:null};
        }
        if(path==="ranks")return ranks(query.get("kind")||"level");
        if(path==="moderation")return library(pool,u,query,offset);
        if(path==="topics")return topics(query.get("board")||"all",offset,!!u?.admin,query);
        if(path==="topic"){
            const n=id(Number(query.get("id")));
            const review=query.get("review")==="1";
            if(review)requireThat(u?.admin===true,"Administrator required.",403);
            const visible=review?"t.hidden AND (t.trashed_at IS NULL OR t.trashed_at > now()-interval '72 hours')":"NOT t.hidden";
            const [post]=await all(`SELECT t.id,t.created,t.title,t.body,t.locked,t.board,t.pinned,t.edited_at,t.revision,${bugStatus},${identity} FROM road_topics t
                ${byline("t")} WHERE t.id=$2 AND ${visible} AND (t.board<>'staff' OR $3)`,[server,n,!!u?.admin]);
            requireThat(post,"This discussion is unavailable.",404);
            return {...post,replies:await all(`SELECT r.id,r.body,r.created,r.edited_at,r.revision,${identity} FROM road_replies r ${byline("r")}
                WHERE r.topic_id=$2 AND NOT r.hidden AND EXISTS(SELECT 1 FROM road_topics t WHERE t.id=r.topic_id AND ${visible}) ORDER BY r.id LIMIT 21 OFFSET $3`,[server,n,offset])};
        }
        if(path==="player"){
            requireThat(u,"Please sign in.",401);
            const n=id(Number(query.get("id")));
            const [person]=await all(`SELECT ${display},c.user_id FROM characters c ${profile} ${member} ${crests}
                WHERE c.server_id=$1 AND c.id=$2 AND c.deletion_end IS NULL AND coalesce(p.listed,true)`,[server,n]);
            requireThat(person,"Profile unavailable.",404);
            const {user_id,...safe}=person;
            // History only belongs to the public display character. Keep alternate characters private.
            const [primary]=await all(`SELECT c.id FROM characters c ${profile} WHERE c.server_id=$1 AND c.user_id=$2
                AND c.deletion_end IS NULL AND coalesce(p.listed,true) ORDER BY ${order} LIMIT 1`,[server,user_id]);
            const history=primary?.id!==n?await all("SELECT id,title,created,board,left(body,260) excerpt,false reply FROM road_topics WHERE board<>'staff' AND staff_character=$1 AND user_id=$2 AND NOT hidden ORDER BY created DESC,id DESC LIMIT 21 OFFSET $3",[n,user_id,offset]):await all(`SELECT * FROM (
              SELECT id,title,created,board,left(body,260) excerpt,false reply FROM road_topics
               WHERE user_id=$1 AND NOT hidden AND staff_character IS NULL AND board NOT IN ('staff','news')
              UNION ALL SELECT id,title,created,board,left(body,260),false FROM road_topics WHERE board<>'staff' AND user_id=$1 AND staff_character=$3 AND NOT hidden
              UNION ALL SELECT t.id,t.title,r.created,t.board,left(r.body,260),true FROM road_replies r JOIN road_topics t ON t.id=r.topic_id
               WHERE r.user_id=$1 AND NOT r.hidden AND NOT t.hidden AND t.board<>'staff'
            ) posts ORDER BY created DESC,id DESC LIMIT 21 OFFSET $2`,[user_id,offset,n]);
            return {...safe,history};
        }
        if(path==="guild"){
            requireThat(u,"Please sign in.",401);
            const n=id(Number(query.get("id")));
            const [g]=await all(`SELECT ${badge},g.level,g.points,ag.alliance_id,a.leader
                FROM local_guild g ${crests} LEFT JOIN local_alliance a ON a.id=ag.alliance_id
                WHERE g.server_id=$1 AND g.id=$2`,[server,n]);
            requireThat(g,"Guild unavailable.",404);
            const members=await all(`SELECT c.id AS "character",c.charname name,c.level,c.character_type model,m.grade,m.title
                FROM local_guild_member m JOIN characters c ON m.character_id=c.id ${profile}
                WHERE c.server_id=$1 AND m.guild_id=$2 AND c.deletion_end IS NULL AND coalesce(p.listed,true)
                ORDER BY m.grade DESC,c.level DESC,c.id`,[server,n]);
            const allies=g.alliance_id?await all(`SELECT ${badge} FROM local_guild g ${crests}
               WHERE g.server_id=$1 AND ag.alliance_id=$2 ORDER BY g.name`,[server,g.alliance_id]):[];
            const [master]=await all(`SELECT c.id,(SELECT json_agg(i.item_obj_id) FROM character_items i WHERE i.character_id=c.id
                 AND i.slot>=17 AND i.slot<253 AND i.item_obj_id BETWEEN 9268 AND 9271) scrolls FROM characters c
                 JOIN local_guild_member m ON m.character_id=c.id WHERE c.server_id=$1 AND m.guild_id=$2
                 AND c.user_id=$3 AND c.deletion_end IS NULL AND m.grade=3`,[server,n,u.id]);
            return {...g,members,allies,master};
        }
        if(path==="badge"){
            const n=id(Number(query.get("id")));
            const [row]=await all(`SELECT pixels FROM local_guild_crest c JOIN local_guild g ON g.id=c.guild_id WHERE g.server_id=$1 AND c.number=$2
              UNION ALL SELECT pixels FROM local_alliance_crest c JOIN local_alliance a ON a.id=c.alliance_id JOIN local_guild g ON g.id=a.leader WHERE g.server_id=$1 AND c.number=$2 LIMIT 1`,[server,n]);
            requireThat(row,"Icon unavailable.",404);return Array.from(row.pixels);
        }
        if(path==="characters"){
            requireThat(u,"Please sign in.",401);
            return all(`SELECT c.id,c.charname AS name,c.race,c.level,c.exp,c.sp,c.gold,c.strength,c.intelligence,c.stat_points,c.scale,
                c.current_hp,c.current_mp,c.last_logout,c.character_type model,${badge},j.level AS job_level,p.motto,coalesce(p.listed,true) listed,
                (SELECT count(*) FROM character_pets WHERE character_id=c.id) pets,
                (SELECT count(*) FROM character_skills WHERE character_id=c.id) skills,
                (SELECT count(*) FROM character_items WHERE character_id=c.id AND slot>=17 AND slot<253) slots,
                (SELECT json_agg(json_build_object('slot',i.slot,'id',i.item_obj_id,'name',coalesce(l.name,'Item #'||i.item_obj_id),'plus',i.upgrade_level) ORDER BY i.slot)
                    FROM character_items i LEFT JOIN smc_item_lookup l ON l.server_id=c.server_id AND l.item_id=i.item_obj_id
                    WHERE i.character_id=c.id AND i.slot<17) gear
                FROM characters c LEFT JOIN road_profiles p ON p.character_id=c.id AND p.user_id=c.user_id
                LEFT JOIN local_guild_member m ON m.character_id=c.id LEFT JOIN local_guild g ON g.id=m.guild_id ${crests}
                LEFT JOIN character_jobs j ON c.id=j.character_id AND j.server_id=c.server_id
                WHERE c.server_id=$1 AND c.user_id=$2 AND c.deletion_end IS NULL ORDER BY c.level DESC,c.id`,[server,u.id]);
        }
        requireThat(false,"Page not found.",404);
    }
    async function write(path,u,b){
        requireThat(u,"Sign in to continue.",401);
        if(path==="profile"){
            const name=field(b.motto,0,100);
            requireThat(typeof b.listed==="boolean");
            await transaction(pool,async db=>{
                const owned=await db.query("SELECT 1 FROM characters WHERE id=$1 AND server_id=$2 AND user_id=$3 AND deletion_end IS NULL",[id(b.id),server,u.id]);
                requireThat(owned.rowCount,"Character unavailable.",404);
                await db.query(`INSERT INTO road_profiles(character_id,user_id,listed,featured,motto) VALUES($1,$2,$3,$4,$5)
                    ON CONFLICT(character_id) DO UPDATE SET listed=excluded.listed,featured=excluded.featured,motto=excluded.motto,user_id=excluded.user_id`,[b.id,u.id,b.listed,false,name]);
            });
            cached.clear();return {ok:true};
        }
        if(path==="thread"){
            requireThat(boards.includes(b.board)||b.board==="news"||u.admin&&b.board==="staff","Board unavailable.",403);
            const args=[b.board,u.id,field(b.title,3,96),field(b.body,1,4000)];
            if(b.board==="news"){
                const [created]=await all(`INSERT INTO road_topics(board,user_id,title,body,staff_character)
                    SELECT $1,$2,$3,$4,id FROM characters WHERE user_id=$2 AND server_id=$5 AND gm
                    AND deletion_end IS NULL ORDER BY level DESC,exp DESC,id LIMIT 1 RETURNING id`,[...args,server]);
                requireThat(created,"A GM character is required to publish news.",403);
                return created;
            }
            return (await all("INSERT INTO road_topics(board,user_id,title,body) VALUES($1,$2,$3,$4) RETURNING id",args))[0];
        }
        if(path==="reply"){
            return transaction(pool,async db=>{
                const updated=await db.query("UPDATE road_topics SET bumped=now() WHERE id=$1 AND NOT locked AND NOT hidden AND (board<>'staff' OR $2) RETURNING id",[id(b.id),!!u.admin]);
                requireThat(updated.rowCount,"Discussion is closed.",409);
                await db.query("INSERT INTO road_replies(topic_id,user_id,body) VALUES($1,$2,$3)",[b.id,u.id,field(b.body,1,4000)]);
                return {ok:true};
            });
        }
        if(path==="crest"){
            requireThat(typeof b.alliance==="boolean" && Number.isSafeInteger(b.expected) && b.expected>=0);
            requireThat(b.expected>0?b.pixels===null:Array.isArray(b.pixels)&&b.pixels.length===256&&b.pixels.every(n=>Number.isInteger(n)&&n>=0&&n<=255));
            const [code,data]=await agent.call("crest",{account:u.id,character:id(b.character),guild:id(b.guild),alliance:b.alliance,expected:b.expected,pixels:b.pixels});
            requireThat(code===200,data.error||"Crest not changed.",code);
            cached.clear();return {ok:true};
        }
        if(path==="moderate")return moderate(pool,server,u,b);
        requireThat(false,"Not found.",404);
    }
    return {read,write,sample};
}
