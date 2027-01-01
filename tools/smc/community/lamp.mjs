import {randomBytes,randomUUID} from "node:crypto";
import {requireThat} from "./accounts.mjs";

const problems={
    funds:"You need 10 Premium Silk. Normal Silk cannot buy Cleaners.",
    empty:"Buy a Lamp Cleaner first.",
    full:"Make room in your Item Chest before calling the Genie.",
    duplicate:"This order was already processed. Check recent activity.",
    offline:"The prize list is unavailable. No charge was made."
};

export function magicLamp(pool,server){
    // Only same-origin readers can obtain a ticket. Bind it to the displayed
    // account, including guest sign-in, and consume before the first await.
    const tickets=new Map();
    // WinINet shares cookies between processes. The page selects a window,
    // and a separate HttpOnly cookie proves that this browser opened it.
    const windows=new Map();
    const expired="Reopen the Lamp from your game character.";
    const cookie=slot=>"__Secure-RRLamp-"+slot+"=";
    function prune(){
        for(const [slot,s] of windows)if(s.until<=Date.now())windows.delete(slot);
    }
    async function open(mall,query,res){
        prune();
        requireThat(windows.size<3000,"Try again later.",503);
        const slot=randomBytes(16).toString("hex");
        const token=randomBytes(32).toString("hex");
        try{
            await mall.gate(query,res,{open(id,username,handle){
                for(const [key,s] of windows)if(s.id===id)windows.delete(key);
                windows.set(slot,{id,username,handle,slot,token,until:Date.now()+600000});
            }});
        }catch(err){
            if(err.status===403)requireThat(false,expired,403);
            throw err;
        }
        res.setHeader("Set-Cookie",cookie(slot)+token+"; Path=/community/lamp; Max-Age=600; HttpOnly; Secure; SameSite=Strict");
        return slot;
    }
    async function current(mall,req,slot){
        prune();
        const s=windows.get(slot);
        requireThat(s && (req.headers.cookie||"").split(/;\s*/).includes(cookie(slot)+s.token),expired,403);
        requireThat(await mall.live(s.id,s.handle) && windows.get(slot)===s && s.until>Date.now(),expired,403);
        return s;
    }
    async function view(user){
        const request=randomUUID();
        const now=Date.now();
        while(tickets.size>=4096 || tickets.values().next().value?.expires<=now)
            tickets.delete(tickets.keys().next().value);
        tickets.set(request,{account:user?.id,slot:user?.slot,expires:now+600000});
        const {rows:poolRows}=await pool.query("SELECT * FROM road_lamp_pool($1) ORDER BY ref",[server]);
        const rooms=poolRows.filter(p=>p.room);
        const common=poolRows.filter(p=>!p.room);
        requireThat(rooms.length===4 && common.length===3 && new Set(poolRows.map(p=>p.code)).size===7,
            problems.offline,503);
        const info={request,rooms,common,server};
        if(!user)return info;
        const {rows:[balance]}=await pool.query(`SELECT
            coalesce((SELECT premium FROM silk_wallet WHERE user_id=$1),0) AS premium,
            coalesce((SELECT cleaners FROM road_lamp_wallet WHERE account=$1),0) AS cleaners`,[user.id]);
        const {rows:history}=await pool.query(`SELECT created,room,prize FROM road_lamp_receipt
            WHERE account=$1 AND shard=$2 ORDER BY created DESC LIMIT 10`,[user.id,server]);
        return {...info,...balance,username:user.username,history};
    }
    function consume(user,body){
        const ticket=tickets.get(body.request);
        tickets.delete(body.request);
        requireThat(ticket && ticket.account===user?.id && ticket.slot===user?.slot && ticket.expires>Date.now(),
            "This page expired or the account changed. Refresh before trying again.",409);
    }
    async function order(user,body){
        requireThat(user,"Sign in first.",401);
        requireThat(body.op==="buy" ? body.room===undefined :
            body.op==="draw" && typeof body.room==="string" && body.room.length<=24);
        const args=[user.id,server,body.request,body.op,body.room??null];
        // Recheck at the spend, including when the game closed after viewing.
        const {rows:[{status}]}=user.slot ? await pool.query(
            "SELECT CASE WHEN road_f10_live($2,$1,$6) THEN road_lamp($1,$2,$3,$4,$5) ELSE 'expired' END AS status",
            [...args,user.handle]) : await pool.query("SELECT road_lamp($1,$2,$3,$4,$5) AS status",args);
        requireThat(status!=="expired",expired,403);
        requireThat(status==="ok",problems[status]||"Invalid order.",409);
        const {rows:[receipt]}=await pool.query("SELECT room,prize FROM road_lamp_receipt WHERE account=$1 AND request_id=$2",
            [user.id,body.request]);
        return receipt;
    }
    return {view,consume,order,open,current};
}
