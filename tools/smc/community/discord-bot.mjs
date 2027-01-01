import {readFileSync,statSync,writeFileSync,renameSync} from "node:fs";
import {join} from "node:path";
import {subscriptionSync} from "./supporters.mjs";
import {startRoleSync} from "./discord-roles.mjs";
import {roleMapping} from "./discord-settings.mjs";
import {protect} from "./mail.mjs";

const noPing={parse:[],repliedUser:false};
const safe=value=>String(value).replace(/\x02\d+\x03/g,"[item]")
    .replace(/[\x00-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]/g," ").replaceAll("`","'").replaceAll("@","＠").slice(0,450);
const format=n=>BigInt(n??0).toLocaleString("en-US");
export function relayMessage(row){
    const content=row.speaker==null?"**RustyRoad** · "+safe(row.body):
        "```ansi\n\x1b[1;33m"+safe(row.speaker)+" : "+safe(row.body)+"\x1b[0m\n```";
    return {content,allowedMentions:noPing,flags:4};
}
export async function stats(pool,server,discord,host,roster=false){
    const {rows}=await pool.query(`SELECT d.user_id,c.charname,c.level,c.gold,g.name guild,j.level job,
        a.kills,a.spent,a.earned,(SELECT started FROM community_tracking LIMIT 1) started
        FROM road_discord d JOIN road_accounts w ON d.user_id=w.user_id
        JOIN users u ON w.user_id=u.id AND lower(u.email)=w.email
        LEFT JOIN characters c ON c.user_id=d.user_id AND c.server_id=$1 AND c.deletion_end IS NULL
        LEFT JOIN character_activity a ON a.character_id=c.id
        LEFT JOIN local_guild_member m ON m.character_id=c.id
        LEFT JOIN local_guild g ON m.guild_id=g.id AND g.server_id=c.server_id
        LEFT JOIN character_jobs j ON j.character_id=c.id AND j.server_id=c.server_id
        WHERE d.discord_id=$2 ORDER BY c.level DESC,c.id`,[server,discord]);
    const top=rows[0];
    if(!top)return linkHelp(host);
    if(!top.charname)return "Your account is linked. Create a character on Rusty to start tracking stats.";
    if(roster){
        const lines=rows.slice(0,8).map(row=>"`"+safe(row.charname).slice(0,50)+"` · Lv. "+row.level+
            " · Guild `"+safe(row.guild||"None").slice(0,50)+"` · "+format(row.gold)+" gold");
        return ["**Your characters** · "+rows.length,...lines,
            "[Manage characters](https://"+host+"/#account)"].join("\n");
    }
    const sum=key=>format(rows.reduce((total,row)=>total+BigInt(row[key]??0),0n));
    const date=new Date(top.started).toISOString().slice(0,10);
    return ["**RustyRoad · Your characters**",
        "Highest level · `"+safe(top.charname)+"` · Lv. "+top.level+" · Guild `"+safe(top.guild||"None")+"` · Job Lv. "+(top.job??0),
        "Characters · "+rows.length+"     Gold held · "+sum("gold"),
        "**Across active characters since "+date+" UTC**",
        "Monsters killed · "+sum("kills"),"Gold spent · "+sum("spent"),"Gold earned · "+sum("earned")].join("\n");
}
export async function silk(pool,discord,host){
    // Resolve the caller and the account-wide wallet in one read. Do not
    // cache account data or rely on a Discord display name or role.
    const {rows:[w]}=await pool.query(`SELECT b.normal,b.premium,b.seconds,s.hourly,s.hourly_premium,s.afk_minutes
        FROM road_discord d JOIN road_accounts w ON d.user_id=w.user_id
        JOIN users u ON w.user_id=u.id AND lower(u.email)=w.email
        LEFT JOIN silk_wallet b ON b.user_id=d.user_id
        LEFT JOIN silk_settings s ON s.singleton
        WHERE d.discord_id=$1`,[discord]);
    if(!w)return linkHelp(host);
    const lines=["**Your Silk balance**","Normal Silk · **"+format(w.normal)+"**",
        "Premium Silk · **"+format(w.premium)+"**"];
    if(w.hourly>0){
        const left=3600-(w.seconds??0);
        lines.push("Hourly reward · "+format(w.hourly)+(w.hourly_premium?" Premium":" Normal")+" Silk",
            "Active time remaining · "+Math.floor(left/60)+"m "+left%60+"s");
        if(w.afk_minutes)lines.push("Progress pauses after "+w.afk_minutes+" min AFK.");
    }else lines.push(w.hourly===0?"Hourly Silk is paused.":"Hourly rate unavailable.");
    lines.push("[Open the Item Mall](https://"+host+"/#mall)");
    return lines.join("\n");
}
function linkHelp(host){
    return "Link your Discord from [Account settings](https://"+host+"/#security). Sign in on the website and choose **Link Discord**. Never send your password in chat.";
}
const relative=ms=>"<t:"+Math.ceil(ms/1000)+":R>";
function events(report){
    const s=report.seasonal,c=report.carnival;
    const rows=(s?.events??[]).map(e=>{
        const time=e.active?e.end:e.start;
        return "• **"+safe(e.name).slice(0,70)+"** · "+(e.active?"ends ":"starts ")+relative(time)
            +(e.active&&e.key==="winter"&&s.goal>0?" · "+format(s.flakes)+" / "+format(s.goal)+" Snowflakes":"");
    });
    if(c?.windows?.length){
        const when=c.windows[0][c.active?"end":"start"];
        rows.push("• **Balloon Carnival** · "+(c.active?"ends ":"starts ")+safe(when).slice(0,16)+" Chicago time");
    }
    return ["**Active and upcoming events**",...(rows.length?rows.slice(0,8):["No events scheduled."])];
}
function uniques(report){
    const alive=report.uniques.filter(b=>b.alive);
    const next=report.uniques.filter(b=>!b.alive&&Number.isFinite(b.remaining)&&b.remaining>=0)
        .sort((a,b)=>a.remaining-b.remaining).slice(0,3);
    const name=b=>"`"+safe(b.name).replace(/^MOB_/,"").replaceAll("_"," ").slice(0,60)+"`";
    const lines=["**Public Uniques** · "+alive.length+" of "+report.uniques.length+" alive"];
    if(alive.length)lines.push(alive.slice(0,10).map(name).join(", ")+(alive.length>10?" and "+(alive.length-10)+" more":""));
    if(next.length)lines.push("**Next respawns**",...next.map(b=>name(b)+" · "+relative(report.sampled+b.remaining)));
    if(!report.uniques.length)lines.push("No public spawns are being tracked.");
    return lines;
}
async function worldReply({readWorld,host},page,render){
    const {report}=await readWorld();
    if(!report)return "Live world data is unavailable. Try again shortly.";
    return [...render(report),"[View all "+page+"](https://"+host+"/#"+page+")"].join("\n");
}

const linked=`FROM road_discord d JOIN road_accounts w ON w.user_id=d.user_id AND w.verified
    JOIN users u ON u.id=w.user_id AND lower(u.email)=w.email`;
const masters=linked+` JOIN characters c ON c.user_id=d.user_id AND c.server_id=$1 AND c.deletion_end IS NULL
    JOIN local_guild_member m ON m.character_id=c.id AND m.grade=3
    JOIN local_guild g ON g.id=m.guild_id AND g.server_id=c.server_id`;

async function recruit({pool,server},id){
    const {rows}=await pool.query(`WITH eligible AS (SELECT g.id,d.discord_id ${masters} WHERE d.discord_id=$2)
        INSERT INTO road_recruitment(server_id,discord_id,guild_id)
        SELECT $1,discord_id,id FROM eligible WHERE (SELECT count(*) FROM eligible)=1
        ON CONFLICT(server_id,discord_id) DO UPDATE SET guild_id=excluded.guild_id,created=now()
        RETURNING guild_id`,[server,id]);
    return rows.length?"Your guild is listed in /guilds for seven days. Use /recruit-stop to remove it.":
        "Link a verified account with exactly one guild master on this server to list a guild.";
}
async function guilds({pool,server}){
    const {rows}=await pool.query(`SELECT g.name,g.level ${masters}
        JOIN road_recruitment r ON r.server_id=g.server_id AND r.guild_id=g.id AND r.discord_id=d.discord_id
        WHERE r.created>now()-interval '7 days' ORDER BY r.created DESC LIMIT 24`,[server]);
    return rows.length?["**Recruiting guilds** · Contact a guild in game.",
        ...rows.map(g=>"`"+safe(g.name).slice(0,32)+"` · Lv "+g.level)].join("\n"):"No guilds are currently recruiting.";
}
async function sales({pool,server,host},id){
    const {rows}=await pool.query(`INSERT INTO road_sale_subscriber(server_id,discord_id)
        SELECT $1,d.discord_id ${linked} WHERE d.discord_id=$2
        ON CONFLICT DO NOTHING RETURNING discord_id`,[server,id]);
    if(!rows.length&&!(await pool.query("SELECT 1 FROM road_sale_subscriber WHERE server_id=$1 AND discord_id=$2",[server,id])).rowCount)
        return linkHelp(host);
    return "Sale DMs enabled. Allow direct messages from this server. Use /sales-stop to turn them off.";
}

// Claim notices once, grouping by seller. No character, price, buyer or item is sent.
// Delivery is best effort. Never fall back to a public channel if DMs are closed.
export async function saleAlerts({pool,server},send){
    await pool.query("DELETE FROM road_recruitment WHERE server_id=$1 AND created<now()-interval '7 days'",[server]);
    await pool.query("DELETE FROM road_sale_notice WHERE server_id=$1 AND created<now()-interval '24 hours'",[server]);
    const {rows}=await pool.query(`WITH target AS (SELECT d.discord_id ${linked}
        JOIN road_sale_notice n ON n.discord_id=d.discord_id AND n.server_id=$1
        GROUP BY d.discord_id ORDER BY min(n.created) LIMIT 5)
        DELETE FROM road_sale_notice n USING target t WHERE n.server_id=$1 AND n.discord_id=t.discord_id
        RETURNING n.discord_id`,[server]);
    for(const id of new Set(rows.map(r=>r.discord_id))){
        const n=rows.filter(r=>r.discord_id===id).length;
        await send(id,{content:"RustyRoad · "+(n===1?"One consignment listing sold.":n+" consignment listings sold.")+
            " Visit the consignment trader to check your proceeds. Use /sales-stop to disable these DMs.",allowedMentions:noPing}).catch(()=>{});
    }
}

const partyLine=p=>"Party #"+p.id+" · Lv "+p.min+"–"+p.max+" · "+p.size+"/"+p.limit;
async function partyList({readWorld}){
    const {report}=await readWorld();
    if(!report)return "Live party matching is unavailable.";
    return report.parties?.length?["**Open parties** · Join through Party Matching in game.",
        ...report.parties.slice(0,20).map(partyLine)].join("\n"):"No open parties listed.";
}

// Keep help, dispatch and guild registration on the same list.
const commands=[
    {name:"help",description:"Show all commands and where to use them",run:({config})=>[
        "**RustyRoad commands** · Only you can see these replies.",
        ...commands.filter(c=>!c.account).map(line),
        "**Linked account** · Use these in <#"+config.stats+">.",
        ...commands.filter(c=>c.account).map(line)
    ].join("\n")},
    {name:"link",description:"Find out how to link your game account",run:({host})=>linkHelp(host)},
    {name:"status",description:"Check logins and connected players",run:async({observe})=>
        health(await observe())?.content??"Server status is unavailable. Try again shortly."},
    {name:"events",description:"See active and upcoming events",run:ctx=>worldReply(ctx,"events",events)},
    {name:"uniques",description:"See live Uniques and upcoming respawns",run:ctx=>worldReply(ctx,"uniques",uniques)},
    {name:"parties",description:"See open in-game party matching slots",run:partyList},
    {name:"guilds",description:"See guilds recruiting this week",run:guilds},
    {name:"recruit",description:"List your guild publicly for seven days as guild master",account:true,run:recruit},
    {name:"recruit-stop",description:"Remove your recruitment listing",account:true,run:async({pool,server},id)=>{
        await pool.query("DELETE FROM road_recruitment WHERE server_id=$1 AND discord_id=$2",[server,id]);
        return "Your guild recruitment listing is off.";
    }},
    {name:"sales",description:"Enable private consignment sale DMs",account:true,run:sales},
    {name:"sales-stop",description:"Disable sale DMs and clear queued notices",account:true,run:async({pool,server},id)=>{
        await pool.query("DELETE FROM road_sale_subscriber WHERE server_id=$1 AND discord_id=$2",[server,id]);
        return "Sale DMs are off.";
    }},
    {name:"silk",description:"Check Normal and Premium Silk and hourly progress",account:true,
        run:({pool,host},id)=>silk(pool,id,host)},
    {name:"characters",description:"List your characters, levels, guilds and gold",account:true,
        run:({pool,server,host},id)=>stats(pool,server,id,host,true)},
    {name:"stats",description:"View your linked RustyRoad account stats privately",account:true,
        run:({pool,server,host},id)=>stats(pool,server,id,host)}
];
const line=c=>"`/"+c.name+"` · "+c.description;

export async function registerCommands(rest,route){
    // Upsert our own commands only, preserving other server integrations.
    const current=await rest.get(route);
    for(const {name,description} of commands){
        const existing=current.find(c=>c.type===1&&c.name===name);
        if(existing?.description===description&&!existing.options?.length)continue;
        await rest.post(route,{body:{name,description,type:1}});
    }
}
export async function command(interaction,config,services){
    if(!interaction.isChatInputCommand()||interaction.guildId!==config.guild)return;
    const cmd=commands.find(c=>c.name===interaction.commandName);
    if(!cmd)return;
    await interaction.deferReply({flags:64});
    let content;
    if(cmd.account&&interaction.channelId!==config.stats){
        content="Use /"+cmd.name+" in <#"+config.stats+">.";
    }else{
        try{content=await cmd.run({...services,config},interaction.user.id)}
        catch{content="That information is temporarily unavailable. Try again shortly."}
    }
    await interaction.editReply({content,allowedMentions:noPing});
}
export function health(snapshot,now=Date.now()){
    const rpc=snapshot?.rpc;
    if(!snapshot||now-snapshot.checked>=30000)return null;
    const online=!!(snapshot.gateway&&snapshot.database&&snapshot.agent&&rpc?.healthy&&rpc.accepting);
    const count=Number.isInteger(rpc?.sessions)?rpc.sessions+" connected":"";
    return {online,content:online?"🟢 **Rusty is online** · Accepting logins"+(count?" · "+count:""):
        "🔴 **Rusty is offline** · Logins unavailable"};
}

export function statusPanel({send,edit,latest,retire,save,state={}}){
    let failures=0,previous=state.online,content="",last=0;
    async function cleanup(){
        if(!state.retired||state.retired===state.id)return;
        try{await retire(state.retired)}catch(e){if(e.code!==10008)throw e}
        delete state.retired;
        save(state);
    }
    return async (snapshot,now=Date.now())=>{
        await cleanup();
        const next=health(snapshot,now);
        if(!next)return;
        if(next.online)failures=0;
        else if(++failures<2)return;
        const changed=previous!==next.online;
        // Edits don't move messages in Discord. Check the real channel tail
        // even when the player count hasn't changed or the bot just restarted.
        let tail;
        if(state.id){
            try{tail=await latest()}catch(e){
                // Installations without Read Message History can still edit
                // the known status without guessing which message is last.
                if(e.code!==50013)throw e;
                tail=state.id;
            }
        }
        const covered=tail&&tail!==state.id;
        const announce=state.id&&changed&&previous!==undefined;
        if(tail&&!covered&&!changed&&content&&(content===next.content||now-last<60000))return;
        const payload={content:next.content,allowedMentions:noPing};
        if(announce)await send({...payload,content:next.online?
            "🟢 Rusty is back online. You can log in again.":"🔴 Rusty stopped accepting logins.",
            nonce:"rr-c-"+state.id,enforceNonce:true});
        if(state.id&&!covered&&!announce){
            try{await edit(state.id,payload)}catch(e){if(e.code!==10008)throw e;state.id=null}
        }
        if(!state.id||covered||announce){
            const old=state.id;
            const replacement=await send({...payload,flags:4096,
                ...(old?{nonce:"rr-p-"+old,enforceNonce:true}:{})});
            if(old&&old!==replacement.id)state.retired=old;
            state.id=replacement.id;
        }
        previous=next.online;last=now;content=next.content;state.online=previous;save(state);
        await cleanup();
    };
}

// Compare only consecutive fresh public samples. A restart is a baseline,
// never a spawn wave. A disappearance on its own is not a credited kill.
export function worldAlerts({readWorld,readLeaders,readPvP,send,host,state={},save}){
    let previousArena,lastPartyAlert=0;
    let prev;
    const announced=new Set(state.countdowns||[]);
    const title=name=>"`"+safe(name).replace(/^MOB_/,"").replaceAll("_"," ").slice(0,60)+"`";
    return async function poll(){
        const {report:r,stats}=await readWorld();
        if(!r){prev=undefined;return}
        if(prev&&r.sampled<=prev.sampled)return;
        const lines=[];
        if(prev&&r.sampled-prev.sampled<=60000){
            if(r.sampled-lastPartyAlert>=60000 && Array.isArray(prev.parties)){
                const open=new Set(prev.parties.map(p=>p.id));
                const added=(r.parties||[]).filter(p=>!open.has(p.id));
                if(added.length){
                    lines.push(partyLine(added[0])+" · "+(added.length>1?(added.length-1)+" more · ":"")+"See /parties.");
                    lastPartyAlert=r.sampled;
                }
            }
            const last=new Map(prev.uniques.map(b=>[b.id,b]));
            for(const b of r.uniques){
                const old=last.get(b.id);
                if(!old)continue;
                const kill=b.defeated>Math.max(old.defeated||0,prev.sampled-5000)&&b.defeated<=r.sampled+5000;
                if(kill)lines.push(title(b.name)+" was defeated"+(b.killer?" by "+title(b.killer):"")+".");
                if(b.alive&&(!old.alive||kill))lines.push(title(b.name)+" has appeared.");
            }
        }
        prev=r;
        const arena=readPvP?.();
        const report=arena?.report;
        if(report && previousArena && report.at>previousArena.at && report.at-previousArena.at<=60000){
            for(const {id,name} of arena.modes){
                const row=report.rows.find(v=>v.id===id);
                const old=previousArena.rows.find(v=>v.id===id);
                if(old && row?.enabled && row.closes && row.closes!==old.closes){
                    lines.push(title(name)+" registration is open until "+safe(row.closes)+" (server time).");
                }
                const recent=(report.recent||[]).filter(m=>m.mode===id&&m.at>previousArena.at&&m.at<=report.at&&m.totals.some(n=>n>0));
                if(recent.length){
                    const [w,d,l]=recent.reduce((s,m)=>s.map((n,i)=>n+m.totals[i]),[0,0,0]);
                    lines.push(title(name)+" · "+recent.length+" finished · "+w+" won, "+d+" drew, "+l+" lost.");
                }
            }
        }
        previousArena=report;
        const pending=new Set();
        for(const event of r.seasonal?.events||[]){
            const time=event.active?event.end:event.start;
            const id=[event.key,time,event.active].join("/");
            if(time>r.sampled&&time-r.sampled<=900000){
                pending.add(id);
                if(!announced.has(id))lines.push(title(event.name)+(event.active?" ends ":" starts ")+relative(time)+".");
            }
        }
        const prior=[...announced].join(",");
        for(const id of announced)if(!pending.has(id))announced.delete(id);
        if(lines.length){
            const shown=lines.slice(0,10);
            if(shown.length<lines.length)shown.push("And "+(lines.length-shown.length)+" more world updates.");
            await send({content:shown.join("\n"),allowedMentions:noPing});
            for(const id of pending)announced.add(id);
        }
        if(prior!==[...announced].join(",")){
            state.countdowns=[...announced];
            save?.(state);
        }
        const now=new Date(r.sampled),day=now.toISOString().slice(0,10);
        if(now.getUTCDay()===1&&now.getUTCHours()>=12&&state.week!==day){
            const top=await Promise.all(["level","jobs","guilds"].map(readLeaders));
            const leaders=top.map((rows,i)=>["Characters","Jobs","Guilds"][i]+" · "+
                (rows.slice(0,3).map(r=>title(r.name||r.guild)).join(", ")||"No entries"));
            await send({content:["**Weekly RustyRoad report**",format(stats.recent)+" characters logged out in the past 7 days.",
                "**Current leaders**",...leaders,"https://"+host+"/#rankings"].join("\n"),allowedMentions:noPing});
            state.week=day;
            save(state);
        }
    };
}

async function connect(services,config){
    const {pool,server,observe,dir,host}=services;
    const {Client,Events,Routes,GatewayIntentBits}=await import("discord.js");
    const client=new Client({intents:[GatewayIntentBits.Guilds],allowedMentions:noPing});
    const fault=()=>console.error("Discord operation failed. Check installation, channel access and service health.");
    client.on(Events.Error,fault);
    let timer,stopRoles,subscriptions,closed=false;
    function close(){closed=true;clearInterval(timer);stopRoles?.();subscriptions?.close();client.destroy().catch(()=>{})}
    client.on(Events.InteractionCreate,i=>command(i,config,services).catch(fault));
    async function start(){
        if(client.user.id!==config.app)throw Error("Application mismatch");
        const load=async id=>{
            const channel=await client.channels.fetch(id);
            if(channel?.guildId!==config.guild||!channel.isSendable())throw Error("Invalid Discord channel");
            return channel;
        };
        const [status,globals]=await Promise.all([load(config.status),load(config.globals),load(config.stats)]);
        await registerCommands(client.rest,Routes.applicationGuildCommands(config.app,config.guild)).catch(fault);
        const file=join(dir,"discord-status-"+config.app+"-"+config.status+".json");
        let state;
        try{state=JSON.parse(readFileSync(file,"utf8"))}catch{}
        state??={};
        const save=value=>{writeFileSync(file+".tmp",JSON.stringify(value));renameSync(file+".tmp",file)};
        const panel=statusPanel({state,save,send:p=>status.send(p),edit:(id,p)=>status.messages.edit(id,p),
            latest:async()=> (await status.messages.fetch({limit:1,cache:false})).first()?.id,
            retire:async id=>{
                const old=await status.messages.fetch({message:id,force:true,cache:false});
                if(old.author.id===client.user.id&&/^(🟢|🔴) \*\*Rusty is (online|offline)\*\* · /.test(old.content))
                    await old.delete();
            }});
        const alerts=config.worldAlerts===true&&worldAlerts({...services,state,save,send:p=>!closed&&status.send(p)});
        let working=false,check=0,notifying=false;
        async function direct(id,payload){
            const member=await status.guild.members.fetch({user:id,force:true});
            if(!closed)await member.send(payload);
        }
        async function tick(){
            if(working||closed||!client.isReady())return;
            working=true;
            let refresh=false;
            try{
                if(Date.now()>=check){
                    check=Date.now()+10000;
                    refresh=true;
                    if(alerts)await alerts().catch(fault);
                    if(!notifying){
                        notifying=true;
                        saleAlerts(services,direct).catch(fault).finally(()=>{notifying=false});
                    }
                    await pool.query(`INSERT INTO community_relay(server_id,active_until) VALUES($1,now()+interval '30 seconds')
                        ON CONFLICT(server_id) DO UPDATE SET active_until=excluded.active_until`,[server]);
                }
                const queued=await pool.query(`SELECT id,speaker,body,created>now()-interval '90 seconds' AS fresh
                    FROM community_outbox WHERE server_id=$1 ORDER BY speaker IS NOT NULL,id LIMIT 20`,[server]);
                for(const row of queued.rows){
                    if(closed||!client.isReady())break;
                    if(row.fresh){
                        const target=row.speaker===null?status:globals;
                        await target.send({...relayMessage(row),nonce:"rr-"+row.id,enforceNonce:true});
                        if(target===status)refresh=true;
                    }
                    await pool.query("DELETE FROM community_outbox WHERE server_id=$1 AND id=$2",[server,row.id]);
                }
            }catch{fault();check=0}finally{
                try{
                    if(refresh&&!closed&&client.isReady())await panel(await observe());
                }catch{fault()}finally{working=false}
            }
        }
        if(!closed){timer=setInterval(tick,3000);timer.unref();await tick()}
        if(!closed&&config.subscriptions!==false)subscriptions=subscriptionSync({pool,client,Routes,guild:config.guild,report:fault});
        if(!closed){
            const report=()=>console.error("Discord role sync unavailable. Check role IDs, hierarchy, Manage Roles and Server Members Intent.");
            try{
                const ids=roleMapping(dir,config);
                if(ids)stopRoles=startRoleSync({ids,client,Routes,guild:config.guild,pool,report});
            }catch{report()}
        }
    }
    client.once(Events.ClientReady,()=>start().catch(()=>{fault();close()}));
    client.login(config.token).catch(()=>{fault();close()});
    return {close,ready:()=>!!timer&&!closed&&client.isReady(),failed:()=>closed,subscriptions:()=>subscriptions?.read()};
}

export function discordService(options){
    const file=join(options.dir,"discord.protected");
    let config,bot,stamp,busy=false,closed=false,retry=0;
    async function refresh(){
        if(busy||closed)return;
        busy=true;
        try{
            const current=statSync(file,{throwIfNoEntry:false,bigint:true})?.mtimeNs.toString();
            if(!current){bot?.close();config=bot=stamp=undefined;return}
            if(current===stamp&&(!bot?.failed()||Date.now()<retry))return;
            const next=JSON.parse(await protect(readFileSync(file,"utf8").trim(),true));
            if(!["app","guild","stats","globals","status"].every(k=>/^[1-9]\d{16,19}$/.test(next[k]))||!next.secret||!next.token)throw Error();
            if(closed)return;
            bot?.close();bot=undefined;stamp=current;
            if(next.paused){config=undefined;return}
            config=next;retry=Date.now()+60000;
            bot=await connect(options,next);
            if(closed)bot.close();
        }catch{stamp=undefined;console.error("Discord setup unavailable. Check the protected configuration.")}
        finally{busy=false}
    }
    const watcher=setInterval(refresh,15000);watcher.unref();refresh();
    return {connected:revision=>stamp===revision&&!!bot?.ready(),settings:()=>config,subscriptions:()=>bot?.subscriptions(),close(){closed=true;clearInterval(watcher);bot?.close()}};
}
