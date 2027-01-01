import {site} from "./index.mjs";
import {jsonBody} from "../request.mjs";
import {download} from "./patch.mjs";
import {createServer} from "node:http";
import {mkdirSync,writeFileSync} from "node:fs";
import test from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync,readFileSync,rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomBytes } from "node:crypto";
import pg from "pg";
import bcrypt from "bcryptjs";
import { accounts,email } from "./accounts.mjs";
import { brevo } from "./mail.mjs";
import { world } from "./world.mjs";

test("Discord terms and privacy are public HTML pages with reciprocal links",async t=>{
    const dir=mkdtempSync(join(tmpdir(),"portal-policy-"));
    t.mock.method(pg.Pool.prototype,"query",async()=>({rows:[{elevated:false}]}));
    const app=await site({database:"postgres://127.0.0.1/unused",root:dir,dir,
        settings:{server:1,publicHost:"test.invalid"},mailAdapter:{enabled:false},
        observe:async()=>null,reply(res,status,data,type){Object.assign(res,{status,data,type})}});
    t.after(async()=>{await app.close();rmSync(dir,{recursive:true,force:true})});
    const terms="/community/discord-terms",privacy="/community/discord-privacy";
    for(const [url,other] of [[terms,privacy],[privacy,terms]]){
        for(const method of ["GET","HEAD"]){
            const res={};
            assert.equal(await app.handle({url,method,headers:{}},res,true),true);
            assert.equal(res.status,200);
            assert.equal(res.type,"text/html; charset=utf-8");
            assert.ok(res.data.toString().includes('href="'+other+'"'));
        }
    }
});

test("native lamp keeps the incoming fragment for a one-time game exchange",async t=>{
    const dir=mkdtempSync(join(tmpdir(),"portal-lamp-"));
    t.mock.method(pg.Pool.prototype,"query",async()=>({rows:[{elevated:false}]}));
    const app=await site({database:"postgres://127.0.0.1/unused",root:dir,dir,
        settings:{server:1,publicHost:"test.invalid"},mailAdapter:{enabled:false},
        observe:async()=>null,reply(res,status,data,type){Object.assign(res,{status,data,type})}});
    t.after(async()=>{await app.close();rmSync(dir,{recursive:true,force:true})});
    for(const ua of ["Trident/7.0","Mozilla"]){
        const req={url:"/genie?jid=example&key=discard",method:"GET",headers:{"user-agent":ua}};
        const res={writeHead(status,headers){Object.assign(this,{status,headers})},end(){}};
        assert.equal(await app.handle(req,res,true),true);
        assert.equal(res.status,200);
        assert.match(res.data.toString(),/lamp\.js/);
        assert.doesNotMatch(res.data.toString(),/key=discard/);
        await app.handle({...req,url:"/community/magic-lamp"},res,true);
        assert.equal(res.status,200);
        assert.match(res.data.toString(),/lamp\.js/);
    }
});

test("game Lamp is isolated per window, checks liveness and never uses a website session",async t=>{
    const dir=mkdtempSync(join(tmpdir(),"portal-lamp-link-"));
    const sessions=new Map(),spent=[];
    let active=true;
    t.mock.method(pg.Pool.prototype,"query",async(sql,args)=>{
        if(sql.includes("road_f10_open")){
            const [,id,key,handle]=args;
            if(sessions.has(id)||key!=="a".repeat(30))return {rows:[]};
            sessions.set(id,handle);
            return {rows:[{account:id,player:"Player"+id}]};
        }
        if(sql.includes("CASE WHEN road_f10_live")){
            assert.equal(args[5],sessions.get(args[0]));
            spent.push(args[0]);
            return {rows:[{status:"ok"}]};
        }
        if(sql.includes("road_f10_live"))return {rows:[{ok:active&&sessions.get(args[1])===args[2]}]};
        if(sql.includes("road_lamp_pool"))return {rows:Array.from({length:7},(_,code)=>({code,room:code<4?"Room"+code:null}))};
        if(sql.includes("road_lamp_receipt"))return {rows:[]};
        if(sql.includes("silk_wallet"))return {rows:[{premium:10,cleaners:0}]};
        if(sql.includes("road_remember"))throw Error("Must not use website sessions");
        return {rows:[{elevated:false}]};
    });
    const app=await site({database:"postgres://127.0.0.1/unused",root:dir,dir,jsonBody,
        settings:{server:1,publicHost:"test.invalid"},mailAdapter:{enabled:false},
        observe:async()=>null,reply(res,status,data){Object.assign(res,{status,data})}});
    t.after(async()=>{await app.close();rmSync(dir,{recursive:true,force:true})});
    async function call(slot,cookie,body,secure=true,more={}){
        const req={url:"/community/lamp",method:body?"POST":"GET",
            headers:{"x-forwarded-for":"127.0.0.1","content-type":"application/json",
                "x-rusty-lamp":"1","x-rusty-window":slot,cookie,...more},
            async *[Symbol.asyncIterator](){yield Buffer.from(JSON.stringify(body))}};
        const res={setHeader(k,v){this[k]=v}};
        await app.handle(req,res,secure);
        return res;
    }
    const login=id=>({ticket:"jid="+id+"&key="+"a".repeat(30)});
    assert.equal((await call("open","",login(1),false)).status,403);
    assert.equal((await call("open","",login(1),true,{origin:"https://other.invalid"})).status,403);
    assert.equal((await call("open","",{ticket:login(1).ticket+"&jid=2"})).status,400);
    const a=await call("open","",login(1)),b=await call("open","",login(2));
    assert.equal(a.status,200);
    assert.match(a["Set-Cookie"],/HttpOnly; Secure; SameSite=Strict/);
    assert.deepEqual(Object.keys(a.data),["slot"]);
    assert.equal((await call("open","",login(1))).status,403);
    const cookie=[a,b].map(r=>r["Set-Cookie"].split(";")[0]).join("; ");
    assert.equal((await call(a.data.slot,b["Set-Cookie"])).status,403);
    const view=async session=>(await call(session.data.slot,cookie)).data;
    assert.equal((await view(a)).username,"Player1");
    assert.equal((await view(b)).username,"Player2");
    const order={op:"buy",request:(await view(a)).request};
    assert.equal((await call(b.data.slot,cookie,order)).status,409);
    order.request=(await view(a)).request;
    assert.equal((await call(a.data.slot,cookie,order)).status,200);
    assert.equal((await call(a.data.slot,cookie,order)).status,409);
    order.request=(await view(a)).request;
    active=false;
    assert.equal((await call(a.data.slot,cookie,order)).status,403);
    assert.deepEqual(spent,[1]);
});

test("account addresses normalize and reject invalid input",()=>{
    assert.equal(email(" Test@Example.Org "),"test@example.org");
    for(const v of ["bad","a..b@example.org","test@invalid","x@a.net\r\nBCC:fake"])assert.throws(()=>email(v));
});

test("Windows setup requires emailed code and saves only protected key",{skip:process.platform!=="win32"},async t=>{
    const dir=mkdtempSync(join(tmpdir(),"sender-"));
    t.after(()=>rmSync(dir,{recursive:true,force:true}));
    const key="xkeysib-"+randomBytes(36).toString("hex"),owner={id:1,email:"owner@example.invalid"};
    let sent;
    t.mock.method(globalThis,"fetch",async(url,o)=>{
        assert.equal(url,"https://api.brevo.com/v3/smtp/email");
        assert.ok(o.headers["api-key"]===key);
        sent=JSON.parse(o.body);
        return {ok:true,json:async()=>({messageId:"mock"})};
    });
    const setup=()=>brevo(dir,"https://site.example.org");
    const m=setup();
    await m.test(owner.email,key,owner);
    const code=sent.textContent.match(/[A-F0-9]{10}/)[0];
    assert.equal(m.enabled,false);
    assert.equal(m.enable(code,{id:2}),false);
    assert.ok(m.enable(code,owner));
    assert.ok(!readFileSync(join(dir,"community-sender.json"),"utf8").includes(key));
    await setup().deliver("reset",owner.email,"ticket");
    assert.ok(sent.textContent.includes("https://site.example.org/#reset/ticket"));
    m.disable();
    assert.equal(setup().enabled,false);
});

const url=process.env.RUSTY_PORTAL_TEST_DATABASE;
test("disposable portal account, password reset, forum moderation and character ownership",{skip:!url},async t=>{
    assert.equal(new URL(url).hostname,"127.0.0.1");
    const pool=new pg.Pool({connectionString:url});
    t.after(()=>pool.end());
    const {extras}=await import("./extras.mjs");
    const launcher=extras({pool});
    await assert.rejects(launcher.notices({admin:false}),e=>e.status===403);
    assert.ok(Array.isArray(await launcher.notices({admin:true})));
    const login="Qa"+randomBytes(5).toString("hex"),address=login.toLowerCase()+"@example.invalid";
    const password=randomBytes(10).toString("hex");
    let token,resolve;
    const mail={enabled:true,deliver:async(action,to,v)=>{token=v;resolve?.()}};
    const api=accounts(pool,mail),req={headers:{}};
    const res={setHeader:(name,v)=>{assert.match(v,/HttpOnly; SameSite=Strict;.*Secure/);req.headers.cookie=v.split(";")[0]}};
    const call=async(path,b)=>api.handle(path,b,await api.current(req,true),req,res,true);
    await call("signup",{login,email:address,password});
    const u=await api.current(req,true);
    assert.ok(u && !u.admin && !u.verified && !u.password);
    assert.equal(await api.current(req,false),null);
    const verification=token;
    await call("verify",{token});
    await assert.rejects(call("verify",{token:verification}));
    assert.ok((await api.current(req,true)).verified);
    const game=world(pool,1);
    const report=await game.write("thread",u,{board:"bugs",title:"Broken bridge",body:"Test report"});
    assert.ok((await game.read("topics",null,new URLSearchParams("board=bugs"))).some(r=>r.id===report.id));
    await assert.rejects(game.write("profile",u,{id:2147483647,listed:true,featured:true,motto:"test"}),{status:404});
    const {id}=await game.write("thread",u,{board:"general",title:"QA topic",body:"QA body"});
    await assert.rejects(game.write("moderate",u,{action:"lock",id}),{status:403});
    await game.write("moderate",{...u,admin:true},{action:"lock",id});
    await assert.rejects(game.write("reply",u,{id,body:"later"}),{status:409});
    await game.write("moderate",{...u,admin:true},{action:"hide",id});
    await assert.rejects(game.read("topic",u,new URLSearchParams({id})),{status:404});
    const admin={...u,admin:true}, draft={title:"Server news",body:"Welcome aboard!"};
    const query=params=>new URLSearchParams(params);
    for(const board of ["news","staff"]) {
        await assert.rejects(game.write("thread",u,{...draft,board}),{status:403});
    }
    const staff=await game.write("thread",admin,{...draft,board:"staff"});
    assert.deepEqual(await game.read("topics",u,query({saved:String(staff.id)})),[]);
    assert.ok((await game.read("topics",admin,query({board:"staff",saved:String(staff.id),search:"server NEWS",sort:"popular"}))).some(t=>t.id===staff.id));
    assert.deepEqual(await game.read("topics",admin,query({board:"staff",saved:"",sort:"unanswered"})),[]);
    await assert.rejects(game.read("topic",u,query(staff)),{status:404});
    await assert.rejects(game.read("topics",null,query({board:"staff"})),{status:404});
    await assert.rejects(game.write("reply",u,{...staff,body:"Hello"}),{status:409});
    assert.equal((await game.read("topic",admin,query(staff))).board,"staff");
    await assert.rejects(game.write("thread",admin,{...draft,board:"news",staff_character:1}),{status:403});
    const {rows:[owner]}=await pool.query("SELECT user_id id FROM characters WHERE server_id=1 AND gm AND deletion_end IS NULL LIMIT 1");
    if(owner){
    const news=await game.write("thread",owner,{...draft,board:"news"});
    const post=await game.read("topic",null,query(news));
    assert.ok((await pool.query("SELECT id FROM characters WHERE gm AND id=$1 AND user_id=$2",[post.character,owner.id])).rowCount);
    await game.write("reply",u,{...news,body:"Hello"});
    assert.equal((await game.read("topic",null,query(news))).replies.length,1);
    assert.ok((await game.read("launcher",null,query())).some(item=>item.id===news.id));
    assert.ok((await game.read("topics",admin,query())).every(item=>!["news","staff"].includes(item.board)));
    await game.write("moderate",admin,{...news,action:"hide"});
    }
    for(const path of ["player","guild"])await assert.rejects(game.read(path,null,query({id:1})),{status:401});
    const fake=world(pool,1,null,{call:async (action,payload)=>{
        assert.equal(action,"crest");assert.equal(payload.account,u.id);return [200,{}];
    }});
    const crest={guild:1,account:999,character:1,expected:0,alliance:false,pixels:Array(256).fill(0)};
    await assert.rejects(fake.write("crest",u,{...crest,pixels:[256]}));
    await fake.write("crest",u,crest);
    await game.write("moderate",admin,{...staff,action:"hide"});

    const next=password+"2";
    async function resetLink(){
        const delivered=new Promise(r=>{resolve=r});
        await call("forgot",{email:address});
        await delivered;
        return {token,password:next};
    }
    const expired=await resetLink();
    await pool.query("UPDATE road_mail SET expires=now()-interval '1 minute' WHERE user_id=$1",[u.id]);
    await assert.rejects(call("reset",expired));
    const valid=await resetLink();
    await call("reset",valid);
    await assert.rejects(call("reset",valid));
    assert.equal(await api.current(req,true),null);
    const {rows:[row]}=await pool.query("SELECT password FROM users WHERE id=$1",[u.id]);
    assert.ok(await bcrypt.compare(next,row.password));
    await assert.rejects(call("login",{email:address,password}));
    await call("login",{email:address,password:next,remember:true});
    const restored=accounts(pool,mail),copy={headers:{...req.headers}};
    const remembered=await restored.current(copy,true);
    assert.equal(remembered.id,u.id);
    assert.ok(!("password" in remembered || "password_digest" in remembered));
    await call("logout",{});
    assert.equal(await restored.current(copy,true),null);
    assert.ok(!await accounts(pool,mail).current(copy,true));
    await call("login",{email:address,password:next});
    assert.equal((await api.current(req,true)).id,u.id);
});

test("native release serves only indexed archive entries of the correct length", async t=>{
    const root=mkdtempSync(join(tmpdir(),"launcher-"));
    t.after(()=>rmSync(root,{recursive:true,force:true}));
    const dir=join(root,"launcher-patches","697");
    mkdirSync(join(dir,"media.pk2"),{recursive:true});
    writeFileSync(join(dir,"index.txt"),"20 media.pk2/news.txt\n");
    const file=join(dir,"media.pk2","news.txt");
    writeFileSync(file,Buffer.alloc(20));
    const server=createServer(async(req,res)=>{
        if(!await download(root,req.url,res)){res.writeHead(404);res.end()}
    });
    await new Promise(r=>server.listen(0,"127.0.0.1",r));
    t.after(()=>server.close());
    const base="http://127.0.0.1:"+server.address().port+"/community/patch/697/";
    for(const name of ["index.txt","media.pk2/missing","media.pk2/%2e%2e/index.txt","media.pk2/a%5cb"]){
        assert.equal((await fetch(base+name)).status,404);
    }
    const url=base+"media.pk2/news.txt";
    assert.equal((await (await fetch(base+"media/news.txt")).arrayBuffer()).byteLength,20);
    assert.equal((await (await fetch(url)).arrayBuffer()).byteLength,20);
    writeFileSync(file,Buffer.alloc(19));
    assert.equal((await fetch(url)).status,404);
});

test("Markdown rejects executable markup and remote image embeds",async()=>{
    const {markdown}=await import("./extras.mjs");
    const html=markdown("## Hello\n\n**Bold** <svg onload=alert(1)> [bad](javascript:alert(1)) ![](https://example.invalid)");
    assert.match(html,/<h2>Hello/);assert.match(html,/<strong>Bold/);
    assert.doesNotMatch(html,/<svg|<img|href="javascript:/);
    const guide=markdown("![Settings](/community/guides/bot-training.png)");
    assert.match(guide,/<img src="\/community\/guides\/bot-training\.png" alt="Settings"/);
    for(const path of ["/community/me","//example.invalid","/community/guides/bot-training.png?track=1","data:image/png;base64,AA=="])
        assert.doesNotMatch(markdown("![test]("+path+")"),/<img/);
});

test("standalone launcher art preserves notices and requires a staff account",{skip:!url},async t=>{
    assert.equal(new URL(url).hostname,"127.0.0.1");
    const pool=new pg.Pool({connectionString:url});
    const db=await pool.connect();
    t.after(async()=>{await db.query("ROLLBACK");db.release();await pool.end()});
    await db.query("BEGIN");
    const {extras}=await import("./extras.mjs");
    const {cover}=extras({pool:db}),admin={admin:true};
    const before=async()=> (await db.query("select id,title from news order by id")).rows;
    const notices=await before(),crop=Buffer.alloc(480000,170).toString("base64");
    await assert.rejects(cover({}, {crop}));
    await assert.rejects(cover(admin,{crop:"bad"}));
    await cover(admin,{crop});
    const png=await cover();
    assert.deepEqual([png.readUInt32BE(16),png.readUInt32BE(20)],[400,300]);
    await cover(admin,{remove:true});
    assert.ok(!await cover());
    assert.deepEqual(await before(),notices);
});
test("official tab names map to English store categories",async()=>{
    const {categoryName}=await import("./mall.mjs");
    assert.deepEqual(["ARCHEMY_ATHANASIA","ARCHEMY_ASTRAL","PREMIUM_NASRUN","PREMIUM_NASRUN_ETC","PREMIUM_PREMIUM"].map(k=>categoryName("PRE_MALL_"+k)),
        ["Alchemy Immortal","Alchemy Astral","Devil's Spirit","Extension Gear","Premium Tickets"]);
});

test("public iSRO bot download pairs only with its own source version",async t=>{
    const {extras}=await import("./extras.mjs");
    const dir=mkdtempSync(join(tmpdir(),"bot-release-"));
    t.after(()=>rmSync(dir,{recursive:true,force:true}));
    mkdirSync(join(dir,"downloads"));
    const add=name=>writeFileSync(join(dir,"downloads",name),"abc");
    const site=extras({dir});
    const bot="RustyRoadBot-2.10.1.zip", source="RustyRoadBot-Source-2.10.1.zip";
    add("RustyRoadBot-Source-2.11.0.zip");
    add("RustyRoadBot.zip");
    assert.deepEqual(await site.releases(),[]);
    add("RustyRoadBot-2.9.0.zip");
    add("RustyRoadBot-2.10.1.zip.bak");
    add(bot);
    assert.deepEqual((await site.releases()).map(f=>f.name),[bot]);
    await assert.rejects(site.send("RustyRoadBot-Source-2.11.0.zip",{}),e=>e.status===404);
    await assert.rejects(site.send("RustyRoadBot-2.9.0.zip",{}),e=>e.status===404);
    add(source);
    assert.deepEqual((await site.releases()).map(f=>f.name),[bot,source]);
    const server=createServer((req,res)=>site.send(req.url.slice(1),res));
    await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve));
    t.after(()=>server.close());
    for(const name of [bot,source]){
        const res=await fetch("http://127.0.0.1:"+server.address().port+"/"+name);
        assert.equal(res.headers.get("content-disposition"),'attachment; filename="'+name+'"');
        assert.equal(await res.text(),"abc");
    }
});

test("launcher patcher, client and multi-client have independent downloads", async t=>{
    const {extras}=await import("./extras.mjs");
    const dir=mkdtempSync(join(tmpdir(),"release-"));
    t.after(()=>rmSync(dir,{recursive:true,force:true}));
    mkdirSync(join(dir,"downloads"));
    const add=name=>writeFileSync(join(dir,"downloads",name+".zip"),"abc");
    add("RustyRoad-Launcher-Patcher-1.9.0");
    add("RustyRoad-Launcher-Patcher-1.10.0");
    add("Rusty-Multi-client-1.2.0");
    const {releases,send}=extras({dir});
    const list=await releases();
    assert.deepEqual(list.map(x=>x.name),["RustyRoad-Launcher-Patcher-1.10.0.zip","Rusty-Multi-client-1.2.0.zip"]);
    assert.equal(list[0].hash,"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    await assert.rejects(send("RustyRoad-Launcher-Patcher-1.9.0.zip",{}),/unavailable/);
    add("RustyRoad-Press-Kit-1.701");
    assert.equal((await releases())[2].product,"RustyRoad-Press-Kit");
    add("RustyRoad-1.0");
    assert.equal((await releases())[3].name,"RustyRoad-1.0.zip");
    add("RustyRoad-Launcher-2.0.0");
    add("RustyRoad-Launcher-3.0.0");
    add("RustyRoad-Global-1.696");
    const bridge="Rusty-Development-Bridge-0.1.0";
    add(bridge);
    const site=extras({dir}), admin={admin:true};
    assert.equal((await site.releases())[1].name,"RustyRoad-Launcher-3.0.0.zip");
    await assert.rejects(site.send("RustyRoad-Launcher-2.0.0.zip",{}),e=>e.status===404);
    assert.equal((await site.releases(admin)).at(-1).name,bridge+".zip");
    for(const user of [undefined,{admin:false},{admin:"false"}]){
        assert.deepEqual((await site.releases(user)).map(f=>f.product),["RustyRoad-Global","RustyRoad-Launcher","RustyRoad-Press-Kit","RustyRoad"]);
        await assert.rejects(site.send(bridge+".zip",{},user),e=>e.status===404);
    }
    await assert.rejects(site.send("Rusty-Multi-client-1.2.0.zip",{},admin),e=>e.status===404);
    const game=createServer((req,res)=>site.send("RustyRoad-Global-1.696.zip",res));
    await new Promise(resolve=>game.listen(0,"127.0.0.1",resolve));
    t.after(()=>game.close());
    const read=(range,extra={})=>fetch("http://127.0.0.1:"+game.address().port,{headers:{range,...extra}});
    const part=await read("bytes=1-");
    assert.equal(part.status,206);
    assert.equal(part.headers.get("content-range"),"bytes 1-2/3");
    assert.equal(await part.text(),"bc");
    assert.equal(await (await read("bytes=-1")).text(),"c");
    assert.equal((await read("bytes=3-")).status,416);
    assert.equal(await (await read("bytes=1-",{"If-Range":'"old"'})).text(),"abc");
    const server=createServer((req,res)=>site.send(bridge+".zip",res,admin));
    await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve));
    t.after(()=>server.close());
    const result=await fetch("http://127.0.0.1:"+server.address().port);
    assert.equal(result.headers.get("cache-control"),"private, no-store");
    assert.equal(await result.text(),"abc");
    const zip=join(dir,"downloads","RustyRoad-Global-1.696.zip");
    const oldTag=part.headers.get("etag");
    rmSync(zip);
    writeFileSync(zip,"xyz");
    const updated=await read("bytes=1-",{"If-Range":oldTag});
    assert.equal(updated.status,200);
    assert.notEqual(updated.headers.get("etag"),oldTag);
    assert.equal(await updated.text(),"xyz");
    assert.equal((await releases()).some(f=>Object.hasOwn(f,"key")),false);
    rmSync(zip);
    await assert.rejects(send("RustyRoad-Global-1.696.zip",{}),e=>e.status===404);
});

test("portal routes enforce session, role and character ownership before the game bridge",{skip:!url},async t=>{
    const db=new URL(url);
    assert.equal(db.hostname,"127.0.0.1");
    assert.match(db.pathname,/^\/(?:rr_|test_|qa_)/);
    const dir=mkdtempSync(join(tmpdir(),"portal-routes-"));
    const calls=[];
    const app=await site({database:url,root:dir,dir,settings:{server:1,publicHost:"test.invalid"},
        agent:{call:async name=>{calls.push(name);return [503,{}]}},mailAdapter:{enabled:false},
        observe:async()=>null,jsonBody,reply(res,status,data){
            res.writeHead(status,{"Content-Type":"application/json"});
            res.end(JSON.stringify(data));
        }});
    const http=createServer(async(req,res)=>{
        if(!await app.handle(req,res,false)){res.writeHead(404);res.end()}
    });
    t.after(async()=>{
        http.close();
        await app.close();
        rmSync(dir,{recursive:true,force:true});
    });
    await new Promise(resolve=>http.listen(0,"127.0.0.1",resolve));
    const base="http://127.0.0.1:"+http.address().port+"/community/";
    let cookie="";
    const call=(path,b)=>fetch(base+path,{method:b?"POST":"GET",
        headers:{cookie,"Content-Type":"application/json"},body:b?JSON.stringify(b):undefined});
    for(const path of ["bot-maps","botting?id=1","mall"])assert.equal((await call(path)).status,401);
    const login="Qa"+randomBytes(5).toString("hex");
    const current=randomBytes(10).toString("hex");
    assert.equal((await call("passcode",{})).status,401);
    const signup=await call("signup",{login,email:login+"@example.invalid",password:current});
    assert.equal(signup.status,200);
    cookie=signup.headers.get("set-cookie").split(";")[0];
    const me=await (await call("me")).json();
    assert.equal(me.user.admin,false);
    assert.equal((await call("download-upload",{})).status,403);
    assert.ok(!("password" in me.user));
    assert.equal(me.user.hasPasscode,false);
    const code="012345";
    assert.equal((await call("passcode",{action:"enable",current,code,confirm:code})).status,200);
    const enabled=await (await call("me")).json();
    assert.equal(enabled.user.hasPasscode,true);
    assert.ok(!("passcode" in enabled.user));
    assert.equal((await call("passcode",{action:"disable",current,previous:code})).status,200);
    assert.equal((await (await call("me")).json()).user.hasPasscode,false);
    for(const path of ["history","notices","silk","supporters","download-settings","cover","sender","moderation"])
        assert.equal((await call(path)).status,403,path);
    assert.equal((await call("botting?id=2147483647")).status,404);
    assert.equal((await call("bot-character",{op:"view",id:2147483647})).status,404);
    assert.equal((await call("bot-character",{op:"launch",id:2147483647,version:"1",revision:1,command:0})).status,404);
    assert.equal((await call("bot-map?id=2147483647&region=25000")).status,404);
    assert.equal((await call("bot-chat",{id:2147483647,session:"a".repeat(32)})).status,409);
    assert.equal((await call("botting",{op:"save",text:"a".repeat(21000)})).status,413);
    assert.equal((await call("logout",{})).status,200);
    assert.equal((await call("bot-maps")).status,401);
    assert.deepEqual(calls,[]);
});
