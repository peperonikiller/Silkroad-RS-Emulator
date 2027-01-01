import {RequestError} from "../request.mjs";
import {schedulePurge} from "./moderation.mjs";
import {adminHistory} from "./history.mjs";
import {gameShop} from "./game-shop.mjs";
import {supporterView} from "./supporters.mjs";
import {store} from "./mall.mjs";
import {magicLamp} from "./lamp.mjs";
import {extras,markdown,guideImages} from "./extras.mjs";
import {download} from "./patch.mjs";
import pg from "pg";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { isIP } from "node:net";
import { accounts, email, field, InputError, requireThat } from "./accounts.mjs";
import {readFile as readTile} from "node:fs/promises";
import { botting, outdoorTile, mapOwner, characterRequest, liveMap, dungeonTile, checkChat } from "./botting.mjs";
import {pvpManager} from "../pvp.mjs";
import {economyMonitor} from "./economy.mjs";
import { world } from "./world.mjs";
import {discordAuth} from "./discord-auth.mjs";
import {discordSettings} from "./discord-settings.mjs";
import {discordService} from "./discord-bot.mjs";
import { brevo, protect } from "./mail.mjs";

export async function site({agent,settings,root,dir,observe,reply,jsonBody,mailAdapter,database}) {
    const host=settings.publicHost;
    if(!/^[a-z0-9.-]+$/.test(host)||!Number.isInteger(settings.server))throw Error("Invalid community settings");
    const url=database || await protect(readFileSync(join(dir,"website-db.protected"),"utf8").trim(),true);
    if(!url)throw Error("Missing portal database");
    const pool=new pg.Pool({connectionString:url,max:6,connectionTimeoutMillis:4000,statement_timeout:6000,application_name:"rustyroad-web"});
    pool.on("error",()=>console.error("Community database connection lost"));
    const {rows:[role]}=await pool.query(`SELECT rolsuper OR rolcreatedb OR rolcreaterole OR rolbypassrls
        OR has_column_privilege(current_user,'characters','gold','UPDATE')
        OR has_column_privilege(current_user,'road_accounts','is_admin','UPDATE')
        OR has_column_privilege(current_user,'road_accounts','is_admin','INSERT') AS elevated
        FROM pg_roles WHERE rolname=current_user`);
    if(!role || role.elevated)throw Error("Website requires restricted database permissions");
    const mail=mailAdapter||brevo(dir,"https://"+host);
    const history=adminHistory(pool,settings.server);
    const users=accounts(pool,mail,history);
    const game=world(pool,settings.server,observe,agent);
    const bot=discordService({pool,server:settings.server,observe,dir,host,
        readPvP:()=>{try{return pvpManager(dir).view()}catch{return null}},
        readLeaders:kind=>game.read("ranks",null,new URLSearchParams({kind})),
        readWorld:()=>game.read("world",null,new URLSearchParams())});
    const integration=discordSettings({dir,host,state:bot.connected});
    const discord=discordAuth({pool,host,users,settings:bot.settings});
    const mall=store(pool,settings.server,bot.subscriptions);
    const lamp=magicLamp(pool,settings.server);
    const extra=extras({pool,server:settings.server,dir,root,agent});
    let faces;
    async function portrait(id){
        requireThat(id==="palette"||/^[0-9]{1,8}$/.test(id));
        if(!faces)faces=agent.call("portraits",{}).then(([status,map])=>{
            requireThat(status===200,"Portraits unavailable.",503);return map;
        }).catch(e=>{faces=null;throw e});
        if(id==="palette")return (await faces).palette;
        const png=(await faces).faces[id];
        requireThat(png,"Portrait unavailable.",404);
        return Buffer.from(png,"base64");
    }
    const tiles=new Map();
    const limits=new Map();
    function limit(key,n,ms=60000){
        const now=Date.now();
        if(limits.size>5000){
            for(const [k,v] of limits)if(v.until<=now)limits.delete(k);
            requireThat(limits.size<6000,"Busy. Try again later.",429);
        }
        if(!limits.has(key)||limits.get(key).until<=now)limits.set(key,{until:now+ms,count:0});
        requireThat(++limits.get(key).count<=n,"Please slow down and try again later.",429);
    }
    const native=gameShop(host,limit);
    const escape=s=>s.replace(/[&<>"']/g,ch=>"&#"+ch.charCodeAt(0)+";");
    async function panel(res){
        const standalone=await extra.cover();
        const {rows:[cover]}=await pool.query("SELECT n.id,n.title FROM news n JOIN road_launcher_art a ON n.id=a.id WHERE n.visible ORDER BY n.date DESC,n.id DESC LIMIT 1");
        const news=await game.read("launcher",null,new URLSearchParams());
        const entries=news.length?news:[{title:"Welcome to Rusty",excerpt:"Follow the road from Jangan and find your next adventure."}];
        // Only this scriptless public panel may be embedded by the launcher.
        res.writeHead(200,{"Content-Type":"text/html; charset=utf-8","Cache-Control":"no-cache",
            "Content-Security-Policy":"default-src 'none'; img-src 'self'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'",
            "X-Content-Type-Options":"nosniff","Referrer-Policy":"no-referrer"});
        if(standalone)return res.end('<!doctype html><html><head><title>RustyRoad</title></head><body style="margin:0;background:black"><img width="400" height="300" alt="RustyRoad" src="/community/launcher-image"></body></html>');
        if(cover)return res.end(`<!doctype html><html lang="en"><title>RustyRoad</title><body style="margin:0;background:black"><img width="400" height="300" alt="${escape(cover.title)}" src="/community/notice-art?id=${cover.id}"></body></html>`);
        res.end(`<!doctype html><html lang="en"><head><meta charset="utf-8"><title>RustyRoad news</title><style>
        body{margin:0;width:400px;height:300px;background:#000 url('/community/banner.png') right top/100% auto no-repeat;color:#fff;font:14px Arial;overflow:hidden}
        a{display:block;color:#fff;text-decoration:none;padding:20px;height:260px;background:linear-gradient(transparent,#070604bf 57%,#000)}
        b{font:26px Georgia;text-shadow:0 2px 4px black}span{color:#ffbf78}h1{font:24px/1.08 Georgia;margin:8px 0}section{position:absolute;bottom:14px;width:360px;overflow-wrap:anywhere}
        p{margin:6px 0;line-height:1.35}small{letter-spacing:2px;color:#ffca83}</style></head><body>
        <a target="_blank" rel="noopener noreferrer" href="/#${entries[0].id?"topic/"+entries[0].id:"home"}"><img alt="RustyRoad" width="105" height="35" src="/community/wordmark.png">
        <section><small>SERVER NEWS</small><h1>${escape(entries[0].title.slice(0,65))}</h1>
        <p>${escape(entries[0].excerpt.replace(/[*#_]/g,"").slice(0,96))}</p></section></a></body></html>`);
    }
    async function endpoint(path,query,req,res,secure){
        const posted=req.method==="POST";
        requireThat(posted || req.method==="GET","Unsupported request.",405);
        const ip=secure?String(req.headers["x-forwarded-for"]).split(",").at(-1).trim():"127.0.0.1";
        requireThat(isIP(ip),"Unknown client.",400);
        if(!posted&&path==="mall-icon"){
            limit("mall-icon:"+ip,1800);
            return mall.icon(Number(query.get("id")));
        }
        // A single 128 MiB ZIP can take 586 requests through the proxy.
        if(path==="download-upload"&&posted)limit("upload:"+ip,1500);
        else limit("req:"+ip,600);
        const windowId=req.headers["x-rusty-window"];
        const inGame=path==="lamp" && windowId!==undefined;
        if(inGame){
            requireThat(secure && req.headers["x-rusty-lamp"]==="1" &&
                (!req.headers.origin || req.headers.origin==="https://"+host) &&
                (!req.headers["sec-fetch-site"] || req.headers["sec-fetch-site"]==="same-origin"),
                "Open the Lamp from the game.",403);
            if(windowId==="open"){
                requireThat(posted && req.headers["content-type"]==="application/json");
                limit("lamp-open:"+ip,30);
                const body=await jsonBody(req,2048);
                requireThat(typeof body?.ticket==="string" && body.ticket.length<=1024);
                return {slot:await lamp.open(mall,new URLSearchParams(body.ticket),res)};
            }
            requireThat(/^[0-9a-f]{32}$/.test(windowId),"Reopen the Lamp in game.",403);
        }
        const u=inGame ? await lamp.current(mall,req,windowId) : await users.current(req,secure);
        if(path==="drops"){
            requireThat(u?.admin && !inGame,"Administrator required.",403);
            requireThat(posted && req.headers["content-type"]==="application/json");
            res.setHeader("Cache-Control","private, no-store");
            limit("drops:"+u.id,90);
            const body=await jsonBody(req,2048);
            requireThat(["monsters","items","view","simulate","save"].includes(body?.action));
            const {current,...request}=body;
            if(request.action==="save"){
                limit("drops-edit:"+u.id,10);
                await users.confirmPassword(u,current);
            }
            if(request.action==="simulate")limit("drops-run:"+u.id,10);
            const [status,data]=await agent.call("drops",request);
            requireThat(status===200,data?.error||"Unable to run the drop request.",status);
            if(request.action==="save")await history.record(u,
                `Drop #${request.monster} item #${request.item} changed from ${request.previous} to ${request.ppm} ppm`);
            return data;
        }
        if(path==="download-upload"){
            requireThat(u?.admin===true&&!inGame,"Administrator required.",403);
            requireThat(posted&&req.headers["content-type"]==="application/zip","ZIP required.");
            res.setHeader("Cache-Control","private, no-store");
            const meta=Object.fromEntries(query);
            if(Number(meta.offset)===0)limit("download-start:"+u.id,12);
            const saved=await extra.uploadDownload(u,meta,req);
            if(saved.uploaded)await history.record(u,"Download uploaded",saved.uploaded);
            return saved;
        }
        if(path==="download-settings"){
            requireThat(u?.admin===true&&!inGame,"Administrator required.",403);
            res.setHeader("Cache-Control","private, no-store");
            if(!posted)return extra.manageDownloads(u);
            requireThat(req.headers["content-type"]==="application/json");
            limit("download-edit:"+u.id,30);
            const body=await jsonBody(req,8192);
            requireThat(body&&typeof body==="object"&&!Array.isArray(body));
            const saved=await extra.manageDownloads(u,body);
            await history.record(u,"Downloads updated",saved.product+" · "+(saved.hidden?"hidden":saved.pin||"latest"));
            return saved;
        }
        if(path==="discord-settings"){
            res.setHeader("Cache-Control","private, no-store");
            requireThat(u?.admin,"Administrator required.",403);
            if(!posted){
                limit("discord-view:"+u.id,30);
                return integration.view();
            }
            limit("discord-settings:"+u.id,8);
            requireThat(req.headers["content-type"]==="application/json");
            const body=await jsonBody(req,6000);
            requireThat(body&&typeof body==="object"&&!Array.isArray(body));
            await users.confirmPassword(u,body.current);
            const result=await integration.update(body);
            if(body.action!=="check")await history.record(u,body.action==="pause"?"Discord integration paused":"Discord settings saved");
            return result;
        }
        if(!posted){
            if(path==="lamp"){
                limit("lamp-view:"+ip,90);
                return lamp.view(u);
            }
            if(path==="portrait")return portrait(query.get("id"));
            if(path==="me")return {discord:await discord.summary(u,secure),user:u?{...u,publisher:await game.read("publisher",u,query)}:null,mail:mail.enabled,local:!secure};
            if(path==="supporters")return supporterView(pool,u,bot.subscriptions());
            if(path==="mall"||path==="silk")return mall.view(u,path==="silk");
            if(path==="bot-maps"){
                requireThat(u,"Please sign in.",401);
                const [code,result]=await agent.call("bot-maps",{});
                requireThat(code===200,"Map directory unavailable.",503);
                return result;
            }
            if(path==="bot-map"){
                requireThat(u,"Please sign in.",401);
                limit("tiles:"+u.id,180);
                const region=Number(query.get("region"));
                const status=await mapOwner(pool,settings.server,u,Number(query.get("id")));
                if(query.has("map")){
                    const file=dungeonTile(query);
                    requireThat(file,"Tile unavailable.",404);
                    const png=await readTile(new URL("./dungeon-tiles/"+file,import.meta.url)).catch(()=>null);
                    requireThat(png,"Tile unavailable.",404);
                    return png;
                }
                requireThat(outdoorTile(status,region),"Tile unavailable.",404);
                if(!tiles.has(region)){
                    if(tiles.size>=96)tiles.delete(tiles.keys().next().value);
                    tiles.set(region,agent.call("map-tile",{region}).then(([code,result])=>{
                        requireThat(code===200 && result?.png,"Tile unavailable.",404);
                        return Buffer.from(result.png,"base64");
                    }).catch(err=>{tiles.delete(region);throw err}));
                }
                return tiles.get(region);
            }
            if(path==="botting")return botting(pool,settings.server,u,{id:Number(query.get("id"))});
            if(path==="history")return history.read(u,query);
            if(path==="downloads"){
                res.setHeader("Vary","Cookie");
                res.setHeader("Cache-Control","private, no-store");
                return extra.releases(u);
            }
            if(path==="launcher-image"){
                const png=await extra.cover();requireThat(png,"Image unavailable.",404);return png;
            }
            if(path==="cover"){requireThat(u?.admin,"Administrator required.",403);return {active:!!(await extra.cover())}}
            if(path==="notices")return extra.notices(u);
            if(path==="notice-art")return extra.art(Number(query.get("id")),!!u?.admin);
            if(path==="look"||path==="item")return extra.gear(path,u,Number(query.get("id")));
            if(path==="topic"){
                const topic=await game.read(path,u,query);
                for(const post of [topic,...topic.replies])post.html=markdown(post.body);
                return topic;
            }
            if(path==="sender"){requireThat(!secure&&u?.admin,"Local administrator only.",403);return mail.info()}
            return game.read(path,u,query);
        }
        if(path==="notices"||path==="cover"){
            requireThat(u?.admin,"Administrator required.",403);
            limit("notices:"+u.id,30);
            const body=await jsonBody(req,675000);
            const result=await extra[path](u,body);
            await history.record(u,path==="cover"?(body.remove?"Launcher image removed":"Launcher image saved"):
                body.remove?"Launcher notice removed":body.id?"Launcher notice edited":"Launcher notice created",
                body.id?"#"+body.id:null);
            return result;
        }
        const b=await jsonBody(req,20000);
        requireThat(b && typeof b==="object" && !Array.isArray(b));
        if(path==="lamp"){
            lamp.consume(u,b);
            if(b.op==="login"||b.op==="logout"){
                requireThat(!inGame,"Use the game to switch characters.",403);
                path=b.op;
                b.remember=false;
            }else{
                requireThat(u,"Sign in first.",401);
                limit("silk:"+u.id,30);
                return lamp.order(u,b);
            }
        }
        if(["discord/start","discord/finish","discord/unlink"].includes(path)){
            limit("discord:"+ip,24);
            if(u)limit("discord-user:"+u.id,12);
            return discord.post(path,b,u,req,res,secure);
        }
        if(path==="bot-character"){
            const request=characterRequest(u,b);
            limit("training:"+u.id,40);
            if(b.op!=="view"){
                requireThat(u.verified||!mail.enabled||u.admin,"Confirm your email first.",403);
                requireThat(!agent.restarting,"Wait for the game server to restart.",409);
            }
            await mapOwner(pool,settings.server,u,b.id);
            const [code,result]=await agent.call("bot-character",request);
            requireThat(code===200,code===409||code===400?result?.error||"Refresh the character.":"Character controls unavailable. Refresh before retrying.",code);
            return result;
        }
        if(path==="bot-chat"){
            requireThat(u,"Sign in first.",401);
            limit("chat:"+u.id,80);
            const send=checkChat(b);
            if(send)requireThat(u.verified||!mail.enabled||u.admin,"Confirm your email first.",403);
            await liveMap(pool,settings.server,u,b.id,b.session);
            const [code,result]=await agent.call("bot-chat",{owner:u.id,character:b.id,session:b.session,send});
            requireThat(code===200,code===409?"Session or scroll count changed. Check chat before retrying.":
                code===400||code===413?"Check the chat message and recipient.":
                send?"Delivery unknown. Check chat before retrying.":"Chat unavailable.",code);
            return result;
        }
        if(path==="botting"){
            requireThat(u,"Sign in first.",401);
            requireThat(b.op==="stop"||u.verified||!mail.enabled||u.admin,"Confirm your email first.",403);
            limit("bot:"+u.id,40);
            if(["start","offline","stall"].includes(b.op))requireThat(!agent.restarting,"Wait for the game server to restart.",409);
            return botting(pool,settings.server,u,b);
        }
        if(path==="mall"||path==="silk"){
            requireThat(u,"Sign in first.",401);
            limit("silk:"+u.id,30);
            return mall.apply(u,b,path==="silk");
        }
        if(path==="passcode"){
            requireThat(u,"Please sign in.",401);
            limit("passcode:"+u.id,6,900000);
        }
        if(["login","signup","reset","password","passcode"].includes(path)){
            limit("hash:"+ip,12);
            limit("global:hash",50);
            if(path==="login"||path==="signup")limit("login:"+email(b.email),8);
            if(path==="signup"&&b.link===true)limit("link:"+field(b.login,3,16).toLowerCase(),8);
        }
        if(["signup","resend","forgot"].includes(path)){
            limit("mail:"+ip,6,600000);
            limit("global:mail",30,3600000);
        }
        if(["profile","thread","reply","moderate","crest"].includes(path)){
            requireThat(u,"Please sign in.",401);
            if(path==="crest")limit("crest:"+u.id,5);
            if(path==="thread" || path==="reply")limit(path+":"+u.id,path==="thread"?4:12,60000);
            if(path!=="moderate")requireThat(u.verified||!mail.enabled||u.admin,"Confirm your email from Account to post or change a profile.",403);
            const result=await game.write(path,u,b);
            if(path==="thread"&&["news","staff"].includes(b.board))await history.record(u,"Published · "+b.board,"#"+result.id);
            if(path==="reply"&&u.admin)await history.record(u,"Forum reply","#"+b.id);
            return result;
        }
        if(path==="sender"){
            requireThat(!secure&&u?.admin,"Local administrator only.",403);
            limit("setup",8);
            if(b.action==="test"){
                try{await mail.test(email(b.sender),field(b.key,32,250),u)}
                catch{throw new InputError(400,"Could not send the setup code. Check the Brevo key, verified sender and account activation.")}
            }else if(b.action==="enable"){
                requireThat(mail.enable(field(b.code,10,10).toUpperCase(),u),"Check the setup code or request another one.");
            }else if(b.action==="disable")mail.disable();
            else throw new InputError(400,"Unknown operation.");
            await history.record(u,"Mail setup · "+b.action);
            return mail.info();
        }
        return users.handle(path,b,u,req,res,secure);
    }
    const assets=new Map([["/","index.html"],["/community/banner.png","banner.png"],["/community/wordmark.png","wordmark.png"],["/community/crest.png","crest.png"],["/community/site.css","site.css"],["/community/languages.js","languages.js"],["/community/site.js","site.js"],["/community/world-ui.js","world-ui.js"],["/community/world.css","world.css"],["/community/botting.js","botting.js"],["/community/botting.css","botting.css"],["/community/caravan.js","caravan.js"],["/community/valley.svg","valley.svg"]]);
    assets.set("/community/drops.js","drops.js");
    assets.set("/community/discord-admin.js","discord-admin.js");
    assets.set("/community/discord-callback.js","discord-callback.js");
    assets.set("/community/guide.css","guide.css");
    assets.set("/community/magic-lamp","lamp.html");
    assets.set("/community/lamp.css","lamp.css");
    assets.set("/community/lamp.js","lamp.js");
    assets.set("/community/discord-privacy","discord-privacy.html");
    assets.set("/community/discord-terms","discord-terms.html");
    const stopPurge=schedulePurge(pool);
    for(const path of guideImages)assets.set(path,path.slice("/community/".length));
    const economy=economyMonitor(pool,settings.server,dir);
    const sample=()=>{
        void economy.sample();
        return observe().then(game.sample).catch(()=>{});
    };
    const clock=setInterval(sample,60000);
    clock.unref();
    sample();
    return {host,history,economy:economy.view,close:()=>{bot.close();clearInterval(clock);stopPurge();return pool.end()},current:users.current,logout:users.logout,
        async handle(req,res,secure){
            const [path,qs]=req.url.split("?");
            // A short, fixed path fits the official client shortcut. Never forward input.
            if(path==="/b"&&["GET","HEAD"].includes(req.method)){
                res.writeHead(303,{"Location":"/#forum/bugs","Cache-Control":"no-store","Referrer-Policy":"no-referrer"});
                res.end();
                return true;
            }
            if(path!=="/genie"&&!assets.has(path)&&!path.startsWith("/community/"))return false;
            try{
                if(req.method==="GET"&&path==="/community/discord/callback"&&secure){
                    reply(res,200,Buffer.from('<!doctype html><html lang="en"><meta charset="utf-8"><title>Discord · RustyRoad</title><link rel="stylesheet" href="/community/site.css"><main class="compact"><h1>RustyRoad</h1><p>Checking Discord sign-in…</p><a href="/#login">Return to RustyRoad</a></main><script src="/community/discord-callback.js"></script></html>'),"text/html; charset=utf-8");
                }else if(req.method==="GET" && path==="/genie"){
                    // A redirect with a new fragment discards the native ticket.
                    // Serve the same page directly so it can redeem it over HTTPS.
                    requireThat(secure,"Use HTTPS.",403);
                    reply(res,200,readFileSync(new URL("./lamp.html",import.meta.url)),"text/html; charset=utf-8");
                }else if(req.method==="GET" && path==="/community/lamp-guide"){
                    const {rows:[guide]}=await pool.query(
                        "SELECT id FROM road_topics WHERE board='help' AND pinned AND NOT hidden AND staff_character IS NOT NULL AND title=$1 ORDER BY id LIMIT 1",
                        ["Genie's Lamp and the Daily Quest Manager"]);
                    const classic=/MSIE|Trident/i.test(req.headers["user-agent"]||"");
                    const reader=classic&&guide?"?guide="+guide.id:"";
                    const link=guide?"/"+reader+"#topic/"+guide.id:"/#forum/help";
                    res.writeHead(303,{"Location":link,"Cache-Control":"no-store","Referrer-Policy":"no-referrer"});
                    res.end();
                }else if(req.method==="GET" && path==="/" && new URLSearchParams(qs).has("guide")){
                    // The embedded browser cannot run the modern forum application.
                    // Render the same public topic with the existing visibility and Markdown rules.
                    const query=new URLSearchParams({id:new URLSearchParams(qs).get("guide")});
                    const topic=await game.read("topic",null,query);
                    requireThat(topic.board==="help"&&topic.pinned&&topic.character,"Guide unavailable.",404);
                    const title=escape(topic.title);
                    reply(res,200,Buffer.from(`<!doctype html><html lang="en"><head><meta charset="utf-8">
                        <meta http-equiv="X-UA-Compatible" content="IE=edge"><title>${title}</title>
                        <link rel="stylesheet" href="/community/guide.css"></head><body>
                        <div class="wrap"><h1>${title}</h1><p class="byline">RustyRoad &middot; ${escape(topic.author)}</p>
                        ${markdown(topic.body)}</div></body></html>`),"text/html; charset=utf-8");
                }else if(req.method==="GET" && path==="/community/mall-preview"){
                    // Send web previews to the catalog without forwarding any client query.
                    res.writeHead(303,{"Location":"/#mall","Cache-Control":"no-store","Referrer-Policy":"no-referrer"});
                    res.end();
                }else if(req.method==="GET" && path==="/community/gameMallGate.asp"){
                    limit("mallGate",300);
                    requireThat(secure,"Use HTTPS.",403);
                    await mall.gate(new URLSearchParams(qs),res,native);
                }else if(/^\/community\/game-shop\/[0-9a-f]{32}$/.test(path)&&secure){
                    await native.handle(req,res,new URLSearchParams(qs),mall,path.slice(-32));
                }else if(req.method==="GET" && path==="/community/download"){
                    await extra.send(new URLSearchParams(qs).get("file"),res,await users.current(req,secure));
                }else if(req.method==="GET" && path.startsWith("/community/patch/")){
                    if(!await download(root,path,res))reply(res,404,{error:"File unavailable."});
                }else if(req.method==="GET" && path==="/community/launcher"){
                    limit("panel",360);
                    await panel(res);
                }else if((req.method==="GET" || (req.method==="HEAD" && ["/community/discord-privacy","/community/discord-terms"].includes(path))) && assets.has(path)){
                    const name=assets.get(path),type={html:"text/html",js:"text/javascript",css:"text/css",png:"image/png",svg:"image/svg+xml"}[name.split(".").at(-1)];
                    reply(res,200,readFileSync(new URL("./"+name,import.meta.url)),type+"; charset=utf-8");
                }else{
                    const data=await endpoint(path.slice(11),new URLSearchParams(qs),req,res,secure);
                    if(path==="/community/mall-icon"){
                        res.writeHead(200,{"Content-Type":"image/png","Cache-Control":"public, max-age=86400","X-Content-Type-Options":"nosniff"});
                        res.end(data);
                    }else if(Buffer.isBuffer(data))reply(res,200,data,"image/png");else reply(res,200,data);
                }
            }catch(err){
                if(err instanceof InputError || err instanceof RequestError)reply(res,err.status,{error:err.message});
                else if(err.code==="23505")reply(res,409,{error:"Those details are unavailable. Try linking an existing game account."});
                else if(err instanceof SyntaxError)reply(res,400,{error:"Invalid request."});
                else {console.error("Community request failed",/^[0-9A-Z]{5}$/.test(err.code)?err.code:"unavailable");reply(res,503,{error:"Service unavailable. Please try again."})}
            }
            return true;
        }
    };
}
