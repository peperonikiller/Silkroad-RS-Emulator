import {requireThat} from "./accounts.mjs";

export const defaults={
    radius:30,minutes:45,pace:1200,minHp:30,minMp:0,fullStop:true,
    priority:"nearest",avoidBusy:true,defend:true,partyMobs:false,ranks:[0,1],
    monsters:[],exclude:[],attack:"basic",skills:[],buffs:false,buffSkills:[],
    loot:"all",lootRadius:12,items:[],alerts:true,offlinePotions:false
};
export function validate(raw){
    requireThat(raw && typeof raw==="object"&&!Array.isArray(raw));
    const s={...defaults,...raw};
    requireThat(Object.keys(s).every(k=>Object.hasOwn(defaults,k)));
    for(const [k,min,max] of [["radius",5,100],["minutes",1,480],["pace",700,5000],["minHp",0,95],["minMp",0,95],["lootRadius",1,30]])
        requireThat(Number.isInteger(s[k])&&s[k]>=min&&s[k]<=max,"Check the range of "+k+".");
    for(const k of ["avoidBusy","defend","partyMobs","fullStop","buffs","alerts","offlinePotions"])requireThat(typeof s[k]==="boolean");
    for(const k of ["skills","buffSkills","monsters","exclude","items","ranks"]){
        const v=s[k],max=k==="skills"||k==="buffSkills"?16:100;
        requireThat(Array.isArray(v)&&v.length<=max&&v.every(n=>Number.isInteger(n)&&
            (k==="ranks"?[0,1,3,4,5,6,7,8].includes(n):n>0&&n<=2147483647))&&new Set(v).size===v.length,
            "Use unique numeric IDs, up to "+max+" per list.");
    }
    requireThat(s.ranks.length,"Select at least one monster rank.");
    requireThat(!s.monsters.some(n=>s.exclude.includes(n)),"A monster cannot be on both lists.");
    requireThat(["nearest","weak","rare","center"].includes(s.priority)&&["basic","macro","custom"].includes(s.attack)
        &&["off","all","allow","except"].includes(s.loot));
    requireThat(s.attack!=="custom"||s.skills.length,"Choose at least one attack skill.");
    requireThat(s.loot!=="allow"||s.items.length,"Choose at least one item to collect.");
    return s;
}

export async function botting(pool,server,u,b){
    requireThat(u,"Please sign in.",401);
    const {id,op="view"}=b;
    requireThat(Number.isSafeInteger(id)&&id>0&&id<=2147483647&&["view","save","start","offline","stop"].includes(op));
    const args=[id,server,u.id];
    const owner="c.id=$1 AND c.server_id=$2 AND c.user_id=$3 AND c.deletion_end IS NULL";
    if(op==="save"){
        requireThat(Number.isSafeInteger(b.revision)&&b.revision>=0);
        const settings=validate(b.settings);
        const r=await pool.query(`INSERT INTO character_hunt(character_id,settings,revision)
            SELECT c.id,$4::jsonb,1 FROM characters c WHERE ${owner}
            ON CONFLICT(character_id) DO UPDATE SET settings=excluded.settings,revision=character_hunt.revision+1
            WHERE character_hunt.revision=$5`,[...args,JSON.stringify(settings),b.revision]);
        requireThat(r.rowCount===1,"Settings changed or the character is unavailable. Reload this page.",409);
    }
    if(op==="start"||op==="offline"||op==="stop"){
        const start=op!=="stop";
        if(start)requireThat(typeof b.session==="string"&&/^[0-9a-f]{32}$/.test(b.session)&&Number.isSafeInteger(b.revision)&&Number.isSafeInteger(b.command));
        const r=await pool.query(`UPDATE character_hunt h SET command=command+1,offline=${op==="offline"?"true":"false"},run_session=${start?"h.session_key":"NULL"}
            FROM characters c WHERE h.character_id=c.id AND ${owner}
            ${op==="offline"?"AND (h.status->>'plusUntil')::bigint > extract(epoch from now())*1000":""}
            ${start?"AND h.session_key=$4 AND h.revision=$5 AND h.command=$6 AND h.heartbeat>now()-interval '5 seconds' AND h.status->>'active'='false' AND (h.status->>'seq')::bigint=h.command":""}`,
            start?[...args,b.session,b.revision,b.command]:args);
        requireThat(r.rowCount===1,"The game session changed. Refresh and try again.",409);
    }
    const {rows:[r]}=await pool.query(`SELECT c.charname AS name,c.level,c.character_type AS model,
        h.settings,h.revision,h.command,h.status,h.session_key, (h.status->>'plusUntil')::bigint>extract(epoch from now())*1000 AS plus,h.heartbeat>now()-interval '5 seconds' AS live
        FROM characters c LEFT JOIN character_hunt h ON h.character_id=c.id WHERE ${owner}`,args);
    requireThat(r,"Character unavailable.",404);
    return {id,name:r.name,level:r.level,model:r.model,revision:Number(r.revision),command:Number(r.command),
        plus:!!(r.live&&r.plus),session:r.live?r.session_key:null,status:r.live?r.status:null,settings:{...defaults,...r.settings}};
}
