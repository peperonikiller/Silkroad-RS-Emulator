import test from "node:test";
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";
import {randomBytes} from "node:crypto";
import pg from "pg";
import {accounts} from "./accounts.mjs";
import {discordAuth} from "./discord-auth.mjs";
import {command,registerCommands,relayMessage,silk,stats,statusPanel} from "./discord-bot.mjs";

const host="rusty.invalid";

test("Discord callback clears the code before a same-origin finish request", async()=>{
    const script=readFileSync(new URL("./discord-callback.js",import.meta.url),"utf8");
    const info={},calls=[];
    await runInNewContext(script,{
        URLSearchParams, document:{querySelector:()=>info},
        location:{search:"?code=c&state=s",replace:url=>calls.push(url)},
        history:{replaceState:(_,__,url)=>calls.push(url)},
        fetch:async(url,options)=>{
            calls.push(url,options.referrerPolicy,options.mode,options.redirect,JSON.parse(options.body));
            return {ok:true,json:async()=>({ok:true})};
        }
    });
    assert.deepEqual(calls,["/community/discord/callback","/community/discord/finish",
        "same-origin","same-origin","error",{state:"s",code:"c"},"/#account"]);
});
test("Global messages stay yellow, single-line and unable to ping or break the code block",()=>{
    const result=relayMessage({speaker:"Player",body:"\x02"+"123\x03 @everyone\n```\x1b[0mhello"});
    assert.ok(result.content.startsWith("```ansi\n\x1b[1;33mPlayer : [item]"));
    assert.equal(result.content.match(/```/g).length,2);
    assert.equal(result.content.match(/\x1b/g).length,2);
    assert.ok(!result.content.includes("@everyone"));
    assert.deepEqual(result.allowedMentions.parse,[]);
    assert.ok(!relayMessage({speaker:null,body:"Server restart"}).content.includes("ansi"));
});
const config={guild:"1",stats:"2"};
function caller(commandName,extra={}){
    const replies=[];
    return {commandName,replies,guildId:"1",channelId:"2",user:{id:"456"},isChatInputCommand:()=>true,
        async deferReply({flags}){assert.equal(flags,64);this.deferred=true},
        async editReply({content,allowedMentions}){
            assert.ok(this.deferred);assert.deepEqual(allowedMentions.parse,[]);
            assert.ok(content.length<=2000);replies.push(content);
        },...extra};
}
async function invoke(name,services={},extra={}){
    const i=caller(name,extra);
    await command(i,config,{host,server:1,...services});
    assert.equal(i.replies.length,1);
    return i.replies[0];
}
test("help matches registered guild commands and never replaces unrelated commands",async()=>{
    const current=[{type:1,name:"other"}],created=[];
    const rest={get:async()=>current,post:async(route,{body})=>{
        assert.equal(route,"guild");created.push(body.name);current.push(body);
    }};
    await registerCommands(rest,"guild");
    await registerCommands(rest,"guild");
    assert.deepEqual(created.sort(),["characters","events","guilds","help","link","parties","recruit","recruit-stop","sales","sales-stop","silk","stats","status","uniques"]);
    const help=await invoke("help",{},{channelId:"4"});
    for(const name of created)assert.ok(help.includes("/"+name));
    assert.ok(help.includes("<#2>"));assert.match(await invoke("link"),/rusty\.invalid\/#security/);
});
test("only the caller in the configured guild and channel can retrieve account data",async()=>{
    let calls=0;
    const pool={async query(sql,params){
        calls++;assert.deepEqual(params,sql.includes("silk_wallet")?["456"]:[1,"456"]);
        return {rows:[{charname:"Raven",level:10,guild:"Guild\n@everyone",gold:"9234567890123456",started:0,
            normal:1350,premium:56,seconds:3599,hourly:4,hourly_premium:true,afk_minutes:5}]};
    }};
    for(const name of ["stats","characters","silk"]){
        for(const extra of [{guildId:"3"},{guildId:null},{isChatInputCommand:()=>false}]){
            const i=caller(name,extra);await command(i,config,{pool});assert.ok(!i.deferred);
        }
        assert.equal(await invoke(name,{pool},{channelId:"4"}),"Use /"+name+" in <#2>.");
    }
    assert.equal(calls,0);
    const result=await invoke("silk",{pool});
    for(const text of ["1,350","56","4 Premium Silk","0m 1s","5 min AFK"])assert.ok(result.includes(text));
    for(const name of ["stats","characters"]){
        const output=await invoke(name,{pool});
        assert.match(output,/Raven/);assert.ok(output.includes("9,234,567,890,123,456"));assert.ok(!output.includes("@everyone"));
    }
    assert.equal(calls,3);
});
test("silk separates missing accounts, empty balances, paused rewards and service failures",async()=>{
    const view=rows=>invoke("silk",{pool:{query:async()=>({rows})}});
    assert.match(await view([]),/Link your Discord/);
    const empty=await view([{hourly:0}]);
    assert.match(empty,/Premium Silk · \*\*0\*\*/);assert.match(empty,/paused/);
    const normal=await view([{hourly:2,seconds:0,afk_minutes:0,hourly_premium:false}]);
    assert.match(normal,/2 Normal Silk/);assert.match(normal,/60m 0s/);assert.ok(!normal.includes("AFK"));
    const failed=await invoke("silk",{pool:{query:async()=>{throw Error("secret")}}});
    assert.match(failed,/unavailable/);assert.ok(!failed.includes("secret"));
});
test("server commands use fresh public data, omit operational fields and bound long listings",async()=>{
    const publicData={observe:async()=>({gateway:true,database:true,agent:true,checked:Date.now(),rpc:{healthy:true,accepting:true,sessions:14}}),
        readWorld:async()=>({report:{sampled:100000,uniques:[{alive:false,name:"MOB_TIGER_GIRL",remaining:12500,killer:"private"},
            ...Array.from({length:90},()=>({name:"Ivy",alive:true}))],
            seasonal:{flakes:150,goal:21000,events:[{name:"Freezing Winter",active:true,end:140000,key:"winter"}]},
            carnival:{windows:[{start:"2027-01-03 00:00"}],active:false}}})};
    const server=await invoke("status",publicData,{channelId:"4"});
    assert.match(server,/14 connected/);
    assert.match(await invoke("status",{observe:async()=>({checked:0})}),/unavailable/);
    const uniques=await invoke("uniques",publicData);
    assert.match(uniques,/90 of 91/);assert.match(uniques,/TIGER GIRL.*<t:113:R>/);assert.ok(!uniques.includes("private"));
    const events=await invoke("events",publicData);
    assert.match(events,/150 \/ 21,000 Snowflakes/);assert.match(events,/Balloon Carnival/);
    for(const name of ["events","uniques"])assert.match(await invoke(name,{readWorld:async()=>({report:null})}),/unavailable/);
});
test("status stays last, ignores transient faults and announces one recovery",async()=>{
    const sent=[],retired=[],edits=[],state={};
    let tail;
    const panel=statusPanel({state,latest:async()=>tail,send:async p=>{
        sent.push(p.content);tail=String(sent.length);return {id:tail}},
        retire:async id=>retired.push(id),edit:async(id,p)=>edits.push(p.content),save:()=>{}});
    const up={gateway:true,agent:true,database:true,rpc:{healthy:true,accepting:true,sessions:12},checked:100};
    for(const agent of [true,false,true,true,false,false,false,true,true])await panel({...up,agent},101);
    assert.equal(state.online,true);assert.equal(sent.length,5);assert.equal(edits.length,0);
    assert.match(sent[0],/12 connected/);assert.match(sent[1],/stopped accepting/);
    assert.match(sent[2],/Rusty is offline/);assert.match(sent[3],/back online/);assert.match(sent[4],/12 connected/);
    assert.deepEqual(retired,["1","3"]);
    tail="spider";
    await panel(up,102);await panel(up,103);
    assert.equal(state.id,"6");assert.equal(sent.length,6);assert.deepEqual(retired,["1","3","5"]);
    await panel({...up,checked:70000,rpc:{...up.rpc,sessions:3}},70001);
    assert.equal(edits.length,1);assert.match(edits[0],/3 connected/);
});
test("status rotation survives a failed send and retries only the old panel after restart",async()=>{
    const state={id:"10",online:true};
    const up={gateway:true,agent:true,database:true,rpc:{healthy:true,accepting:true},checked:100};
    let stored,failSend=true,failRetire=true,tail="11",posts=0;
    const deps={latest:async()=>tail,save:s=>stored={...s},edit:async()=>{},
        retire:async id=>{assert.equal(id,"10");if(failRetire)throw Error("busy")},
        send:async p=>{
            if(failSend)throw Error("unavailable");
            assert.equal(p.flags,4096);assert.deepEqual(p.allowedMentions.parse,[]);
            posts++;tail="12";return {id:tail};
        }};
    const panel=statusPanel({...deps,state});
    await assert.rejects(panel(up,101),/unavailable/);assert.equal(state.id,"10");
    failSend=false;
    await assert.rejects(panel(up,102),/busy/);
    assert.equal(stored.id,"12");assert.equal(stored.retired,"10");
    failRetire=false;
    await statusPanel({...deps,state:stored})(up,103);
    assert.equal(stored.retired,undefined);assert.equal(posts,1);
});
test("a missing history permission still lets the bot update the count",async()=>{
    let edited;
    const panel=statusPanel({state:{id:"10",online:true},
        latest:async()=>{throw Object.assign(Error("forbidden"),{code:50013})},
        edit:async(id,p)=>edited=p.content,save:()=>{}});
    await panel({gateway:true,agent:true,database:true,rpc:{healthy:true,accepting:true,sessions:5},checked:100},101);
    assert.match(edited,/5 connected/);
});
test("unknown status message is replaced without deleting another post",async()=>{
    const state={id:"10",online:true};
    const panel=statusPanel({state,latest:async()=>undefined,
        edit:async()=>{throw Object.assign(Error("missing"),{code:10008})},
        send:async()=>({id:"11"}),save:()=>{},retire:async()=>assert.fail("unexpected delete")});
    await panel({gateway:true,agent:true,database:true,rpc:{healthy:true,accepting:true},checked:100},101);
    assert.equal(state.id,"11");
});
const url=process.env.RUSTY_PORTAL_TEST_DATABASE;
test("real portal sessions, private stats, duplicate links, binding, replay and unlink",{skip:!url},async t=>{
    const target=new URL(url);
    assert.equal(target.hostname,"127.0.0.1");assert.match(target.pathname,/^\/(qa_|test_|rr_)/);
    const pool=new pg.Pool({connectionString:url});
    t.after(()=>pool.end());
    const users=accounts(pool,{enabled:false});
    let now=0;
    const id="15"+BigInt("0x"+randomBytes(7).toString("hex")).toString().padStart(17,"0");
    const service=discordAuth({pool,host,users,now:()=>now,settings:()=>({app:"test",secret:"fake"}),
        request:async (url,opts)=>{
            if(url.endsWith("/token")){assert.equal(opts.body.get("code"),"sample");return Response.json({access_token:"mock"})}
            assert.equal(opts.headers.authorization,"Bearer mock");return Response.json({id});
        }});
    function browser(){
        const jar=new Map(),req={headers:{}},res={setHeader:(name,line)=>{
            const [k,v]=line.split(";")[0].split("=");
            jar.set(k,v);req.headers.cookie=[...jar].map(p=>p.join("=")).join("; ");
        }};
        const current=()=>users.current(req,true);
        const post=async(path,b)=>service.post("discord/"+path,b,await current(),req,res,true);
        return {current,post,async signup(){
            const login="Qa"+randomBytes(4).toString("hex");
            await users.handle("signup",{login,email:login.toLowerCase()+"@example.invalid",password:"StrongTest468!"},null,req,res,true);
        },async begin(intent){
            const result=new URL((await post("start",{intent,current:"StrongTest468!"})).url);
            assert.equal(result.searchParams.get("scope"),"identify");
            assert.equal(result.searchParams.get("redirect_uri"),"https://"+host+"/community/discord/callback");
            return {code:"sample",state:result.searchParams.get("state")};
        }};
    }
    const owner=browser(),other=browser(),login=browser();
    await owner.signup();await other.signup();
    await assert.rejects(owner.post("start",{intent:"link",current:"wrong"}),e=>e.status===403);
    const attempt=await owner.begin("link");
    await assert.rejects(other.post("finish",attempt),e=>e.status===403);
    await owner.post("finish",attempt);
    await assert.rejects(owner.post("finish",attempt),e=>e.status===403);
    await assert.rejects(other.post("finish",await other.begin("link")),e=>e.status===409);
    assert.match(await stats(pool,1,id,host),/Create a character/);
    assert.match(await silk(pool,id,host),/Normal Silk · \*\*0\*\*/);
    const uid=(await owner.current()).id,otherId=(await other.current()).id;
    await pool.query("INSERT INTO silk_wallet(user_id,normal,premium) VALUES($1,1234,55),($2,7890,777)",[uid,otherId]);
    const balance=await silk(pool,id,host);
    assert.match(balance,/1,234/);assert.match(balance,/55/);assert.ok(!balance.includes("777"));
    const expired=await login.begin("login");now=310000;
    await assert.rejects(login.post("finish",expired),e=>e.status===403);
    await login.post("finish",await login.begin("login"));
    assert.equal((await login.current()).id,(await owner.current()).id);
    await owner.post("unlink",{current:"StrongTest468!"});
    assert.equal(await login.current(),null);
    assert.match(await stats(pool,1,id,host),/Link your Discord/);
    assert.match(await silk(pool,id,host),/Link your Discord/);
    await assert.rejects(login.post("finish",await login.begin("login")),e=>e.status===401);
});
