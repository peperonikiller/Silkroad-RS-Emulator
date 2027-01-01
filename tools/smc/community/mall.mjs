import {randomBytes} from "node:crypto";
import {requireThat,field,transaction} from "./accounts.mjs";

const positive=n=>Number.isSafeInteger(n)&&n>0&&n<=2147483647;
export function categoryName(tab){
    const key=tab.replace(/^(PRE_)?MALL_/,"");
    return ({ARCHEMY_ATHANASIA:"Alchemy Immortal",PREMIUM_NASRUN:"Devil's Spirit",
        PREMIUM_NASRUN_ETC:"Extension Gear",PREMIUM_PREMIUM:"Premium Tickets"})[key] ??
        key.replaceAll("ARCHEMY","ALCHEMY").replaceAll("_"," ").toLowerCase().replace(/\b\w/g,c=>c.toUpperCase());
}
export function store(pool,server,subscriptions=()=>null){
    async function view(u,admin){
        requireThat(u,"Sign in to the Item Mall.",401);
        if(admin)requireThat(u.admin,"Administrator required.",403);
        const {rows:[wallet]}=await pool.query(`SELECT hourly,hourly_premium,afk_minutes,coalesce(normal,0) AS normal,coalesce(premium,0) AS premium,
            coalesce(seconds,0) AS seconds FROM silk_settings LEFT JOIN silk_wallet ON user_id=$1 WHERE singleton`,[u.id]);
        if(admin)return wallet;
        const {rows:offers}=await pool.query(`SELECT package_id AS id,ref_id AS ref,code,tab,title,premium,price,amount,tooltip,icon_png<>'' AS icon
            FROM silk_catalog WHERE server_id=$1 ORDER BY premium,tab,title,package_id`,[server]);
        return {...wallet,offers:offers.map(o=>({...o,category:categoryName(o.tab)}))};
    }

    async function apply(u,b,admin,handle=null,db=pool){
        requireThat(u,"Sign in first.",401);
        requireThat(admin?u.admin&&["rate","grant","supporter_rate"].includes(b.op):["purchase","convert"].includes(b.op),"Access denied.",403);
        requireThat(typeof b.request==="string"&&/^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/i.test(b.request));
        requireThat(typeof b.premium==="boolean" && (positive(b.units)||["rate","supporter_rate"].includes(b.op)&&b.units===0));
        if(admin)requireThat(b.units<=1000000);
        else if(b.op==="convert"){
            requireThat(b.premium===true&&Object.keys(b).every(k=>["op","request","units","premium"].includes(k)),
                "Only Premium to Normal Silk conversion is available.");
        }else requireThat(positive(b.id)&&positive(b.ref));
        let name=b.op==="grant"?field(b.target,1,40):null;
        if(b.op==="rate"&&b.afk_minutes!==undefined){
            requireThat(Number.isInteger(b.afk_minutes)&&b.afk_minutes>=0&&b.afk_minutes<=1440,
                "AFK timeout must be 0 to 1440 whole minutes.");
            name=String(b.afk_minutes);
        }
        if(b.op==="supporter_rate"){
            requireThat(b.premium&&typeof b.listing==="string");
            name=b.listing||null;
            requireThat(!name||subscriptions()?.tiers.some(t=>t.id===name),
                "Refresh Supporters and choose a current Discord subscription tier.",409);
        }
        let status;
        try{
            // Record the exact target in the same transaction as the wallet entry.
            const {rows}=await db.query(`WITH changed AS (
                SELECT road_silk($1,$2,$3,$4,$5,$6,$7,$8,$9) AS result
            ), logged AS (
                INSERT INTO road_admin_action(shard,actor,operator_name,kind,subject,request)
                SELECT $2,$1,username,'silk',$5,$4 FROM changed,users
                WHERE users.id=$1 AND changed.result='ok' AND $3 IN ('rate','grant','supporter_rate')
            ) SELECT result FROM changed`,
              [u.id,server,handle?(b.op==="convert"?"f10_convert":"f10"):b.op,b.request,handle??name,b.premium,b.units,b.op==="purchase"?b.id:null,b.op==="purchase"?b.ref:null]);
            status=rows[0].result;
        }catch(e){
            requireThat(e.code!=="P1001","Collect items from your Item Chest first.",409);
            requireThat(e.code!=="22003","Balance limit reached.",409);
            throw e;
        }
        const messages={expired:"Reopen F10 to keep shopping.",changed:"Offer changed. Refresh the shop.",missing:"Check the exact character name.",
            duplicate:"Already processed. Refresh to see your balance.",funds:b.op==="convert"?"Insufficient Premium Silk.":"Insufficient Silk."};
        requireThat(status==="ok",messages[status]||"Change declined.",409);
        return {ok:true};
    }

    async function gate(query,res,game){
        const jid=Number(query.get("jid")),key=query.get("key");
        requireThat(query.getAll("jid").length===1&&query.getAll("key").length===1&&
            positive(jid)&&/^[A-Za-z0-9]{30}$/.test(key||""),"Invalid game link.");
        const handle=randomBytes(32).toString("hex");
        const {rows:[owner]}=await pool.query("SELECT * FROM road_f10_open($1,$2,$3,$4)",[server,jid,key,handle]);
        requireThat(owner?.account,"Update the launcher patcher and reopen F10.",403);
        game.open(owner.account,owner.player,handle,res);
    }
    async function live(id,handle){
        const {rows:[row]}=await pool.query("SELECT road_f10_live($1,$2,$3) AS ok",[server,id,handle]);
        return row.ok===true;
    }
    async function icon(id){
        requireThat(positive(id),"Invalid offer.",404);
        const {rows:[row]}=await pool.query("SELECT icon_png FROM silk_catalog WHERE server_id=$1 AND package_id=$2",[server,id]);
        requireThat(row?.icon_png,"Icon unavailable.",404);
        return Buffer.from(row.icon_png,"base64");
    }
    // F10 only. Each pack keeps its own journal key and delivery. Failure on
    // any line rolls back the whole cart, including earlier wallet changes.
    async function checkout(id,handle,orders){
        requireThat(!!handle && orders.length>0 && orders.length<=30);
        return transaction(pool,async db=>{
            for(const order of orders){
                await apply({id},order,false,handle,db);
                // road_silk holds a share lock on this row through COMMIT.
                const {rows:[current]}=await db.query("SELECT amount,code,title FROM silk_catalog WHERE server_id=$1 AND package_id=$2",[server,order.id]);
                requireThat(current && current.amount===order.amount && current.code===order.code && current.title===order.title,
                    "Contents changed. Remove the offer and add it again.",409);
            }
        });
    }
    return {apply,view,gate,icon,live,checkout};
}
