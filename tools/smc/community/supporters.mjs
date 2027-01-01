import {requireThat} from "./accounts.mjs";

const snowflake=id=>typeof id==="string"&&/^[1-9]\d{16,19}$/.test(id);

// A manual Supporter, a server booster and a linked Player are not subscribers.
// Only trust subscription listings attached by Discord in this bot's own guild.
export async function scanSubscriptions(roles,list,observed=new Date()){
    const tiers=roles.filter(r=>r.managed&&snowflake(r.tags?.subscription_listing_id))
        .map(r=>({id:r.tags.subscription_listing_id,name:r.name,role:r.id}));
    const members=[];
    if(tiers.length){
        let after="0";
        for(;;){
            const page=await list(after);
            for(const {user,roles,pending} of page){
                if(!snowflake(user?.id)||!Array.isArray(roles))throw Error("Invalid member");
                if(pending||user.bot||user.system)continue;
                const subscriptions=tiers.filter(t=>roles.includes(t.role)).map(t=>t.id);
                if(subscriptions.length)members.push({id:user.id,name:user.username,subscriptions});
            }
            if(page.length<1000)break;
            const next=page.at(-1).user.id;
            if(BigInt(next)<=BigInt(after))throw Error("Invalid Discord cursor");
            after=next;
        }
    }
    return {tiers,members,observed};
}

// Never pay from a cached admin view. Only a complete, fresh scan reaches SQL.
export async function creditSubscribers(pool,{members,observed,tiers}){
    if(!tiers.length)return;
    const {rows:[settings]}=await pool.query("SELECT supporter_listing,supporter_monthly FROM silk_settings WHERE singleton");
    const listing=settings.supporter_listing;
    if(!settings.supporter_monthly||!tiers.some(t=>t.id===listing))return;
    const ids=members.filter(m=>m.subscriptions.includes(listing)).map(m=>m.id);
    await pool.query("SELECT road_credit_supporters($1,$2,$3)",[listing,ids,observed]);
}

export function subscriptionSync({pool,client,Routes,guild,report}){
    let closed=false,timer,snapshot;
    async function poll(){
        try{
            const observed=new Date();
            const roles=await client.rest.get(Routes.guildRoles(guild));
            const fresh=await scanSubscriptions(roles,after=>client.rest.get(Routes.guildMembers(guild),
                {query:new URLSearchParams({limit:"1000",after})}),observed);
            if(closed)return;
            snapshot=fresh;
            await creditSubscribers(pool,fresh);
        }catch{
            snapshot=null;
            if(!closed)report();
        }
        if(!closed){timer=setTimeout(poll,60000);timer.unref()}
    }
    poll();
    return {
        read:()=>!closed&&snapshot&&Date.now()-snapshot.observed<120000?snapshot:null,
        close(){closed=true;clearTimeout(timer);snapshot=null}
    };
}

export async function supporterView(pool,user,snapshot){
    requireThat(user?.admin===true,"Administrator required.",403);
    const {rows:[settings]}=await pool.query(`SELECT supporter_listing AS listing,supporter_monthly AS units
        FROM silk_settings WHERE singleton`);
    if(!snapshot)return {...settings,observed:null,tiers:[],members:[]};
    const {tiers,members,observed}=snapshot;
    const {rows}=await pool.query(`SELECT m.id,u.username,receipt.units,receipt.credited_at,
        receipt.account=u.id AS current_account
        FROM unnest($1::text[]) m(id)
        LEFT JOIN road_discord d ON d.discord_id=m.id
        LEFT JOIN road_accounts a ON a.user_id=d.user_id
        LEFT JOIN users u ON u.id=d.user_id AND lower(u.email)=a.email
        LEFT JOIN LATERAL (
            SELECT account,units,credited_at FROM road_supporter_credit
            WHERE period=date_trunc('month',now() AT TIME ZONE 'UTC')::date
              AND (discord_hash=sha256(convert_to(m.id,'UTF8')) OR account=u.id)
            ORDER BY account=u.id DESC LIMIT 1
        ) receipt ON true`,[members.map(m=>m.id)]);
    const links=new Map(rows.map(row=>[row.id,row]));
    return {...settings,observed,tiers,members:members.map(m=>({...m,...links.get(m.id)}))};
}
