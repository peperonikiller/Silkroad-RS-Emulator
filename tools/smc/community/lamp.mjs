import {randomUUID} from "node:crypto";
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
    async function view(user){
        const request=randomUUID();
        const now=Date.now();
        while(tickets.size>=4096 || tickets.values().next().value?.expires<=now)
            tickets.delete(tickets.keys().next().value);
        tickets.set(request,{account:user?.id,expires:now+600000});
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
        requireThat(ticket && ticket.account===user?.id && ticket.expires>Date.now(),
            "This page expired or the account changed. Refresh before trying again.",409);
    }
    async function order(user,body){
        requireThat(user,"Sign in first.",401);
        requireThat(body.op==="buy" ? body.room===undefined :
            body.op==="draw" && typeof body.room==="string" && body.room.length<=24);
        const {rows:[{status}]}=await pool.query("SELECT road_lamp($1,$2,$3,$4,$5) AS status",
            [user.id,server,body.request,body.op,body.room??null]);
        requireThat(status==="ok",problems[status]||"Invalid order.",409);
        const {rows:[receipt]}=await pool.query("SELECT room,prize FROM road_lamp_receipt WHERE account=$1 AND request_id=$2",
            [user.id,body.request]);
        return receipt;
    }
    return {view,consume,order};
}
