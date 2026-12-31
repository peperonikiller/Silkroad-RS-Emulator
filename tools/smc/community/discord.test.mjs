import test from "node:test";
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";
import {randomBytes} from "node:crypto";
import pg from "pg";
import {accounts} from "./accounts.mjs";
import {discordAuth} from "./discord-auth.mjs";
import {command,relayMessage,stats,statusPanel} from "./discord-bot.mjs";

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
test("stats only looks up the requesting identity in one guild and channel",async()=>{
    let replies=[],calls=0;
    const config={guild:"1",stats:"2"};
    const i={isChatInputCommand:()=>true,commandName:"stats",user:{id:"456"},guildId:"3",channelId:"2",
        async deferReply({flags}){assert.equal(flags,64)},async editReply({content}){replies.push(content)}};
    const run=()=>command(i,config,async id=>{calls++;assert.equal(id,"456");return "private"});
    await run();assert.equal(replies.length,0);
    i.guildId="1";i.channelId="4";await run();assert.equal(calls,0);
    i.channelId="2";await run();assert.equal(calls,1);assert.equal(replies.at(-1),"private");
});
test("status edits one post, ignores transient faults and announces one recovery",async()=>{
    let sent=[],edits=[],saved;
    const panel=statusPanel({send:async p=>{sent.push(p.content);return {id:"123"}},
        edit:async(id,p)=>{assert.equal(id,"123");edits.push(p.content)},save:s=>saved=s});
    const up={gateway:true,agent:true,database:true,rpc:{healthy:true,accepting:true,sessions:12},checked:100};
    for(const agent of [true,false,true,true,false,false,false,true,true])await panel({...up,agent},101);
    assert.equal(saved.online,true);assert.equal(sent.length,3);assert.equal(edits.length,2);
    assert.match(sent[0],/12 connected/);assert.match(sent[2],/back online/);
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
    const expired=await login.begin("login");now=310000;
    await assert.rejects(login.post("finish",expired),e=>e.status===403);
    await login.post("finish",await login.begin("login"));
    assert.equal((await login.current()).id,(await owner.current()).id);
    await owner.post("unlink",{current:"StrongTest468!"});
    assert.equal(await login.current(),null);
    assert.match(await stats(pool,1,id,host),/Link your Discord/);
    await assert.rejects(login.post("finish",await login.begin("login")),e=>e.status===401);
});
