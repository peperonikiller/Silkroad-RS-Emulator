import { requireThat,field,transaction } from "./accounts.mjs";
function id(v){requireThat(Number.isSafeInteger(v)&&v>0&&v<=2147483647);return v}
const boards=["general","parties","trading","help"];
export function world(pool,server,observe) {
    const all=async(sql,args=[]) => (await pool.query(sql,args)).rows;
    const cached=new Map();
    async function cache(key,build){
        const prev=cached.get(key);
        if(prev && prev.until>Date.now())return prev.value;
        const value=build().catch(e=>{cached.delete(key);throw e});
        cached.set(key,{value,until:Date.now()+15000});return value;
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
               (SELECT count(*)::int FROM local_guild WHERE server_id=$1) guilds
               FROM characters WHERE server_id=$1 AND deletion_end IS NULL`,[server]);
            return row
        }).catch(()=>({}));
        const w=rpc?.world||{};
        return {...counts,online,players:online?rpc.sessions:null,cap:w.max_level,regions:w.loaded_regions,xp:w.exp_rate,sp:w.sp_rate,loot:w.loot_rate};
    }
    async function ranks(kind){
        requireThat(["level","jobs","guilds"].includes(kind));
        return cache(kind,()=>kind==="guilds"?all(`SELECT g.name,g.level,g.points, count(m.character_id)::int members
            FROM local_guild g LEFT JOIN local_guild_member m ON m.guild_id=g.id WHERE g.server_id=$1
            GROUP BY g.id ORDER BY g.level DESC,g.points DESC,g.id LIMIT 50`,[server]):
            all(`SELECT c.charname AS name,c.race,g.name AS guild,p.motto,${kind==="jobs"?"j.level":"c.level"}
            FROM characters c ${kind==="jobs"?"JOIN character_jobs j ON j.character_id=c.id AND j.server_id=c.server_id":""}
            LEFT JOIN road_profiles p ON p.character_id=c.id AND p.user_id=c.user_id
            LEFT JOIN local_guild_member m ON m.character_id=c.id LEFT JOIN local_guild g ON g.id=m.guild_id
            WHERE c.server_id=$1 AND c.deletion_end IS NULL AND coalesce(p.listed,true)
            ORDER BY ${kind==="jobs"?"j.level DESC,j.exp DESC":"c.level DESC,c.exp DESC"},c.id LIMIT 50`,[server]));
    }
    const author=alias=>`coalesce((SELECT c.charname FROM road_profiles p JOIN characters c ON c.id=p.character_id AND c.user_id=p.user_id
        WHERE p.featured AND c.deletion_end IS NULL AND c.server_id=$1 AND p.user_id=${alias}.user_id), (SELECT 'Traveler '||left(handle,8) FROM road_accounts WHERE user_id=${alias}.user_id),'Former traveler') AS author`;
    async function topics(board,offset){
        requireThat(boards.includes(board)||board==="all");
        return all(`SELECT t.id,t.title,t.board,t.bumped,t.locked,${author("t")},
          (SELECT count(*) FROM road_replies r WHERE r.topic_id=t.id AND NOT r.hidden)::int replies
          FROM road_topics t WHERE NOT t.hidden AND ($2='all' OR board=$2)
          ORDER BY t.bumped DESC,t.id DESC LIMIT 21 OFFSET $3`,[server,board,offset]);
    }
    async function read(path,u,query){
        const offset=Number(query.get("page")||0)*20;
        requireThat(Number.isInteger(offset)&&offset>=0&&offset<=100000);
        if(path==="home")return {stats:await stats(),ranks:(await ranks("level")).slice(0,5),topics:(await topics("all",0)).slice(0,4)};
        if(path==="stats")return stats();
        if(path==="ranks")return ranks(query.get("kind")||"level");
        if(path==="topics")return topics(query.get("board")||"all",offset);
        if(path==="topic"){
            const n=id(Number(query.get("id")));
            const [post]=await all(`SELECT t.id,t.created,t.title,t.body,t.locked,t.board,${author("t")} FROM road_topics t
                WHERE t.id=$2 AND NOT hidden`,[server,n]);
            requireThat(post,"This discussion is unavailable.",404);
            return {...post,replies:await all(`SELECT r.id,r.body,r.created,${author("r")} FROM road_replies r
                WHERE topic_id=$2 AND NOT hidden ORDER BY id LIMIT 21 OFFSET $3`,[server,n,offset])};
        }
        if(path==="characters"){
            requireThat(u,"Please sign in.",401);
            return all(`SELECT c.id,c.charname AS name,c.race,c.level,c.exp,c.sp,c.gold,c.strength,c.intelligence,c.stat_points,
                c.current_hp,c.current_mp,c.last_logout,g.name guild,j.level AS job_level,p.motto,coalesce(p.listed,true) listed,
                coalesce(p.featured,false) featured,
                (SELECT count(*) FROM character_pets WHERE character_id=c.id) pets,
                (SELECT count(*) FROM character_skills WHERE character_id=c.id) skills,
                (SELECT count(*) FROM character_items WHERE character_id=c.id AND slot>=17 AND slot<253) slots,
                (SELECT json_agg(json_build_object('name',coalesce(l.name,'Item #'||i.item_obj_id),'plus',i.upgrade_level) ORDER BY i.slot)
                    FROM character_items i LEFT JOIN smc_item_lookup l ON l.server_id=c.server_id AND l.item_id=i.item_obj_id
                    WHERE i.character_id=c.id AND i.slot<17) gear
                FROM characters c LEFT JOIN road_profiles p ON p.character_id=c.id AND p.user_id=c.user_id
                LEFT JOIN local_guild_member m ON m.character_id=c.id LEFT JOIN local_guild g ON g.id=m.guild_id
                LEFT JOIN character_jobs j ON c.id=j.character_id AND j.server_id=c.server_id
                WHERE c.server_id=$1 AND c.user_id=$2 AND c.deletion_end IS NULL ORDER BY c.level DESC,c.id`,[server,u.id]);
        }
        requireThat(false,"Page not found.",404);
    }
    async function write(path,u,b){
        requireThat(u,"Sign in to continue.",401);
        if(path==="profile"){
            const name=field(b.motto,0,100);
            requireThat(typeof b.listed==="boolean"&&typeof b.featured==="boolean");
            await transaction(pool,async db=>{
                const owned=await db.query("SELECT 1 FROM characters WHERE id=$1 AND server_id=$2 AND user_id=$3 AND deletion_end IS NULL FOR SHARE",[id(b.id),server,u.id]);
                requireThat(owned.rowCount,"Character unavailable.",404);
                if(b.featured)await db.query("UPDATE road_profiles SET featured=false WHERE user_id=$1 AND featured",[u.id]);
                await db.query(`INSERT INTO road_profiles(character_id,user_id,listed,featured,motto) VALUES($1,$2,$3,$4,$5)
                    ON CONFLICT(character_id) DO UPDATE SET listed=excluded.listed,featured=excluded.featured,motto=excluded.motto,user_id=excluded.user_id`,[b.id,u.id,b.listed,b.featured,name]);
            });
            cached.clear();return {ok:true};
        }
        if(path==="thread"){
            requireThat(boards.includes(b.board));
            return (await all("INSERT INTO road_topics(board,user_id,title,body) VALUES($1,$2,$3,$4) RETURNING id",
                [b.board,u.id,field(b.title,3,96),field(b.body,1,4000)]))[0];
        }
        if(path==="reply"){
            return transaction(pool,async db=>{
                const updated=await db.query("UPDATE road_topics SET bumped=now() WHERE id=$1 AND NOT locked AND NOT hidden RETURNING id",[id(b.id)]);
                requireThat(updated.rowCount,"Discussion is closed.",409);
                await db.query("INSERT INTO road_replies(topic_id,user_id,body) VALUES($1,$2,$3)",[b.id,u.id,field(b.body,1,4000)]);
                return {ok:true};
            });
        }
        if(path==="moderate"){
            requireThat(u.admin,"Administrator required.",403);
            const sql=new Map([["lock","UPDATE road_topics SET locked=true WHERE id=$1"],["unlock","UPDATE road_topics SET locked=false WHERE id=$1"],
                ["hide","UPDATE road_topics SET hidden=true WHERE id=$1"],["remove","UPDATE road_replies SET hidden=true WHERE id=$1"]]).get(b.action);
            requireThat(sql);
            await pool.query(sql,[id(b.id)]);return {ok:true};
        }
        requireThat(false,"Not found.",404);
    }
    return {read,write};
}
