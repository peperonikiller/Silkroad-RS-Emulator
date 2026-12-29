import {requireThat} from "./accounts.mjs";

export const defaults={
    hpPotion:{item:0,percent:70,checked:false},mpPotion:{item:0,percent:40,checked:false},
    autoStat:"off",training:null,dungeonTraining:null,destination:null,townGates:false,goldReserve:0,allowKeys:false,sellIds:[],
    supply:{enabled:false,hp:5,mp:12,pill:40652,hpQty:0,mpQty:0,pillQty:0,arrows:0,returns:0,horses:0,route:"walk"},
    radius:30,minutes:45,pace:1200,minHp:30,minMp:0,fullStop:true,
    priority:"nearest",avoidBusy:true,defend:true,partyMobs:false,ranks:[0,1],
    monsters:[],exclude:[],attack:"basic",skills:[],buffs:false,buffSkills:[],
    loot:"all",skipLoot:[],imbue:0,speedSkill:0,speedDrug:0,alwaysSpeed:false,devil:false,berserk:false,items:[],alerts:true,offlinePotions:false
};
export function validate(raw){
    requireThat(raw && typeof raw==="object"&&!Array.isArray(raw));
    const s={...defaults,...raw};
    delete s.lootRadius;
    requireThat(["off","str","int"].includes(s.autoStat),"Choose a stat allocation mode.");
    requireThat(Object.keys(s).every(k=>Object.hasOwn(defaults,k)));
    for(const [k,min,max] of [["radius",5,100],["minutes",1,480],["pace",700,5000],["minHp",0,95],["minMp",0,95],...["imbue","speedSkill","speedDrug"].map(k=>[k,0,2147483647])])
        requireThat(Number.isInteger(s[k])&&s[k]>=min&&s[k]<=max,"Check the range of "+k+".");
    for(const k of ["avoidBusy","defend","partyMobs","fullStop","buffs","alerts","offlinePotions","alwaysSpeed","devil","berserk"])requireThat(typeof s[k]==="boolean");
    for(const k of ["skills","buffSkills","monsters","exclude","items","sellIds","ranks"]){
        const v=s[k],max=k==="skills"||k==="buffSkills"?16:100;
        requireThat(Array.isArray(v)&&v.length<=max&&v.every(n=>Number.isInteger(n)&&
            (k==="ranks"?[0,1,3,4,5,6,7,8].includes(n):n>0&&n<=2147483647))&&new Set(v).size===v.length,
            "Use unique numeric IDs, up to "+max+" per list.");
    }
    requireThat(s.training===null || (Array.isArray(s.training)&&s.training.length===2&&s.training.every(Number.isFinite)
        && s.training[0]>=-135*192 && s.training[0]<121*192 && s.training[1]>=-92*192 && s.training[1]<36*192),
        "Choose an outdoor training area.");
    const d=s.dungeonTraining;
    requireThat(d===null||(typeof d==="object" && !Array.isArray(d) && Object.keys(d).length===3 &&
        Number.isInteger(d.region)&&d.region>=32768&&d.region<32800 &&
        Array.isArray(d.point)&&d.point.length===2&&d.point.every(v=>Number.isFinite(v)&&Math.abs(v)<2457.6) &&
        Number.isFinite(d.height)&&Math.abs(d.height)<32768),"Choose a valid dungeon center.");
    requireThat(s.destination===null || s.destination==="world" && s.training || s.destination==="dungeon" && d,"Choose a training center.");
    requireThat(typeof s.townGates==="boolean" && typeof s.allowKeys==="boolean" && Number.isSafeInteger(s.goldReserve) && s.goldReserve>=0 && s.goldReserve<=1e12,"Check travel settings.");
    requireThat(s.ranks.length,"Select at least one monster rank.");
    requireThat(!s.monsters.some(n=>s.exclude.includes(n)),"A monster cannot be on both lists.");
    requireThat(["nearest","weak","rare","center"].includes(s.priority)&&["basic","macro","custom"].includes(s.attack)
        &&["off","all","allow","except"].includes(s.loot));
    requireThat(s.attack!=="custom"||s.skills.length,"Choose at least one attack skill.");
    requireThat(s.loot!=="allow"||s.items.length,"Choose at least one item to collect.");
    requireThat(Array.isArray(s.skipLoot) && s.skipLoot.length<=7 && new Set(s.skipLoot).size===s.skipLoot.length &&
        s.skipLoot.every(k=>["alchemy","ammo","equipment","tokens","gold","elixirs","event"].includes(k)),"Check pickup categories.");
    for(const [key,stop] of [["hpPotion","minHp"],["mpPotion","minMp"]]){
        const row=s[key];
        requireThat(row && typeof row.checked==="boolean" && Object.keys(row).every(k=>["item","checked","percent"].includes(k)) &&
            Number.isInteger(row.percent)&&row.percent>=1&&row.percent<=100&&
            Number.isInteger(row.item)&&row.item>=0&&row.item<=2147483647,"Check potion settings.");
        requireThat(!row.checked||row.item>0&&row.percent>s[stop],"Choose a potion and set its threshold above the stop limit.");
    }
    const v=s.supply;
    requireThat(v && typeof v.enabled==="boolean" && Object.keys(v).every(k=>Object.hasOwn(defaults.supply,k))
        && [5,6,7,8].includes(v.hp) && [12,13,14,15].includes(v.mp) && [40652,40653,40654].includes(v.pill)
        && ["walk","horse","reverse"].includes(v.route),"Check the supply loop.");
    for (const [k,max] of Object.entries({hpQty:2000,mpQty:2000,pillQty:1000,arrows:10000,returns:100,horses:10}))
        requireThat(Number.isInteger(v[k]) && v[k]>=0 && v[k]<=max,"Check supply amounts.");
    requireThat(!v.enabled || ((v.hpQty||v.mpQty||v.pillQty||v.arrows) && (v.route!=="horse"||v.horses>0)),
        "Choose supplies and set a horse count if riding.");
    return s;
}

export async function botting(pool,server,u,b){
    requireThat(u,"Please sign in.",401);
    const {id,op="view"}=b;
    requireThat(Number.isSafeInteger(id)&&id>0&&id<=2147483647&&["view","save","start","offline","stop","stall"].includes(op));
    const args=[id,server,u.id];
    const owner="c.id=$1 AND c.server_id=$2 AND c.user_id=$3 AND c.deletion_end IS NULL";
    if(op==="save"){
        requireThat(Number.isSafeInteger(b.revision)&&b.revision>=0);
        const settings=validate(b.settings);
        const r=await pool.query(`INSERT INTO character_hunt(character_id,settings,revision)
            SELECT c.id,$4::jsonb,1 FROM characters c WHERE ${owner}
            ON CONFLICT(character_id) DO UPDATE SET settings=excluded.settings,revision=character_hunt.revision+1
            WHERE character_hunt.revision=$5 AND (character_hunt.run_session IS NULL OR
                character_hunt.heartbeat<now()-interval '5 seconds' OR (character_hunt.status->>'seq')::bigint=character_hunt.command)`,[...args,JSON.stringify(settings),b.revision]);
        requireThat(r.rowCount===1,"Settings changed or the character is unavailable. Reload this page.",409);
    }
    if(op==="stall"||op==="start"||op==="offline"||op==="stop"){
        const start=op!=="stop",stall=op==="stall";
        if(stall)checkGoods(b.stall);
        // Even a stop must refer to the observed command. A stale tab must not close
        // a later offline hunt or stall. A delayed heartbeat must still allow a stop.
        requireThat(Number.isSafeInteger(b.command)&&b.command>=0);
        requireThat((!start&&b.session===null)||(typeof b.session==="string"&&/^[0-9a-f]{32}$/.test(b.session)));
        if(start)requireThat(Number.isSafeInteger(b.revision)&&b.revision>=0);
        const hunt=start&&!stall;
        const cave=hunt&&b.dungeonKey!=null;
        if(cave) requireThat(typeof b.dungeonKey==="string" && /^\d{5}:\d{1,10}$/.test(b.dungeonKey));
        const r=await pool.query(`UPDATE character_hunt h SET command=command+1,
            settings=${stall?"jsonb_set(h.settings - 'webDungeon','{webStall}',$7::jsonb)":cave?
                "jsonb_set(h.settings - 'webStall','{webDungeon}',h.status->'dungeonKey')":"h.settings - 'webStall' - 'webDungeon'"},offline=${op==="offline"?"true":"false"},run_session=${start?"h.session_key":"NULL"}
            FROM characters c WHERE h.character_id=c.id AND ${owner}
            ${hunt?(cave?"AND h.status->>'dungeon'='true' AND h.status->>'dungeonKey'=$7":"AND coalesce(h.status->>'dungeon','false')='false'"):""}
            ${op==="offline"?"AND h.settings->>'destination' IN ('world','dungeon')":""}
            ${op==="offline"?"AND (h.status->>'plusUntil')::bigint > extract(epoch from now())*1000":""}
            ${op==="start"&&!cave&&b.confirmFinalSales!==true?"AND (coalesce(h.settings->'supply'->>'enabled','false')='false' OR coalesce(h.settings->'sellIds','[]'::jsonb)='[]'::jsonb)":""}
            ${stall?"AND h.status->>'town'='true'":""}
            ${start?"AND coalesce(h.status->>'stall','')='' AND h.session_key=$4 AND h.revision=$5 AND h.command=$6 AND h.heartbeat>now()-interval '5 seconds' AND h.status->>'active'='false' AND (h.status->>'seq')::bigint=h.command":
                "AND h.command=$5 AND (h.session_key=$4 OR ($4 IS NULL AND (h.heartbeat IS NULL OR h.heartbeat<=now()-interval '5 seconds')))"}`,
            start?[...args,b.session,b.revision,b.command,...(stall?[JSON.stringify(b.stall)]:cave?[b.dungeonKey]:[])]:[...args,b.session,b.command]);
        requireThat(r.rowCount===1,"The game session changed. Refresh and try again.",409);
    }
    const {rows:[r]}=await pool.query(`SELECT c.charname AS name,c.level,c.character_type AS model,
        h.settings - 'webStall' - 'webDungeon' - 'lootRadius' AS settings,h.revision,h.command,h.status,h.session_key, (h.status->>'plusUntil')::bigint>extract(epoch from now())*1000 AS plus,h.heartbeat>now()-interval '5 seconds' AS live
        FROM characters c LEFT JOIN character_hunt h ON h.character_id=c.id WHERE ${owner}`,args);
    requireThat(r,"Character unavailable.",404);
    const saleNames={};
    const assigned=[r.settings?.hpPotion?.item,r.settings?.mpPotion?.item].filter(Boolean);
    if(r.live || r.settings?.sellIds?.length || assigned.length){
        const status=r.live?r.status:{};
        const ids=[...new Set([...assigned,...(r.settings?.sellIds||[]),...(status.bag||[]).map(i=>i.id),...(status.inventory||[]).map(i=>i.id),...(status.speedDrugs||[]).map(i=>i[0]),
            ...(status.stats?.rares||[]).map(i=>i[0]),...(status.stall?.listings||[]).map(i=>i.id),...(status.points||[]).filter(i=>i[1]==="drop").map(i=>i[2])])];
        if(ids.length){
            const names=await pool.query("SELECT item_id,name FROM smc_item_lookup WHERE server_id=$1 AND item_id=ANY($2::int[])",[server,ids]);
            status.names=Object.fromEntries(names.rows.map(i=>[i.item_id,i.name]));
            for(const id of [...assigned,...(r.settings?.sellIds||[])])if(status.names[id])saleNames[id]=status.names[id];
        }
    }
    return {id,saleNames,name:r.name,level:r.level,model:r.model,revision:Number(r.revision),command:Number(r.command),
        plus:!!(r.live&&r.plus),session:r.live?r.session_key:null,status:r.live?r.status:null,settings:{...defaults,...r.settings}};
}

export function checkGoods(v){
    requireThat(v && typeof v.title==="string" && v.title.trim().length && /^[ -~]{1,48}$/.test(v.title)
        && typeof v.offline==="boolean" && Array.isArray(v.goods) && v.goods.length>=1 && v.goods.length<=10
        && Object.keys(v).length===3,"Enter a stall title and select 1 to 10 items.");
    const used=new Set();
    for(const line of v.goods){
        requireThat(line && Object.keys(line).length===4 && Number.isInteger(line.slot) && line.slot>=0 && line.slot<=255 &&
            typeof line.token==="string" && /^[a-f0-9]{32}$/.test(line.token) && !used.has(line.slot) &&
            Number.isInteger(line.amount) && line.amount>0 && line.amount<=65535 &&
            Number.isInteger(line.price) && line.price>0 && line.price<=1000000000,"Check quantities and total gold prices.");
        used.add(line.slot);
    }
}
// Only static outdoor terrain can be browsed. Entity data still comes exclusively
// from the signed-in character's live visibility set.
export function outdoorTile(s,region){
    return !!s && (s.owned===true || Number.isInteger(s.region) && s.region>0 && s.region<32800) &&
        Number.isInteger(region) && region>0 && region<32768;
}

// Browsing static tiles requires ownership, never a game heartbeat or a ticket.
// Keep chat's live session check separate.
export async function mapOwner(pool,server,u,id){
    requireThat(u,"Sign in first.",401);
    requireThat(Number.isSafeInteger(id)&&id>0&&id<=2147483647);
    const {rows:[row]}=await pool.query("SELECT id FROM characters WHERE id=$1 AND server_id=$2 AND user_id=$3 AND deletion_end IS NULL",[id,server,u.id]);
    requireThat(row,"Character unavailable.",404);
    return {owned:true};
}
export function characterRequest(u,b){
    requireThat(u,"Please sign in.",401);
    requireThat(Number.isSafeInteger(b.id)&&b.id>0&&b.id<=2147483647);
    requireThat(["view","skill","mastery","str","int","launch"].includes(b.op));
    const request={owner:u.id,character:b.id,op:b.op};
    if(b.op==="view")return request;
    requireThat(typeof b.version==="string" && /^\d{1,10}$/.test(b.version));
    request.version=b.version;
    if(b.op==="launch"){
        requireThat(Number.isSafeInteger(b.revision)&&b.revision>0&&Number.isSafeInteger(b.command)&&b.command>=0);
        return {...request,revision:b.revision,command:b.command};
    }
    requireThat(Number.isInteger(b.target)&&b.target>0&&b.target<=2147483647);
    return {...request,target:b.target};
}

export async function liveMap(pool,server,u,id,session=null){
    requireThat(u,"Sign in first.",401);
    requireThat(Number.isSafeInteger(id)&&id>0&&id<=2147483647);
    const {rows:[row]}=await pool.query(`SELECT h.session_key,h.status->>'region' AS region
        FROM character_hunt h JOIN characters c ON h.character_id=c.id
        WHERE c.id=$1 AND c.server_id=$2 AND c.user_id=$3 AND c.deletion_end IS NULL
        AND h.heartbeat>now()-interval '5 seconds'`,[id,server,u.id]);
    requireThat(row && (session===null||row.session_key===session),"Character session changed.",409);
    return {region:Number(row.region)};
}
export function checkChat(b){
    requireThat(typeof b.session==="string" && /^[a-f0-9]{32}$/.test(b.session));
    const s=b.send;
    if(s==null)return null;
    requireThat(["All","Party","Guild","Union","Whisper","Global"].includes(s.channel)
        && typeof s.text==="string" && s.text.trim() && !/^[./]/.test(s.text.trim()) && !/\p{Cc}/u.test(s.text)
        && [...s.text].length<=(s.channel==="Global"?100:255)
        && Number.isSafeInteger(s.sequence) && s.sequence>0 && typeof s.recipient==="string" && (s.channel!=="Whisper" ||
            (s.recipient.trim() && Buffer.byteLength(s.recipient.trim())<=32 && !/\p{Cc}/u.test(s.recipient))),"Check the message and recipient. Commands are unavailable.");
    return {channel:s.channel,text:s.text.trim(),recipient:s.channel==="Whisper"?s.recipient.trim():"",sequence:s.sequence};
}
export function dungeonTile(query){
    const parts=["map","x","y"].map(k=>query.get(k));
    if(!parts.every(p=>/^\d{1,4}$/.test(p)))return null;
    const [map,x,y]=parts.map(Number);
    return map>=2001&&map<=2027&&x>=110&&x<=145&&y>=110&&y<=145 ? map+"-"+x+"-"+y+".png":null;
}
