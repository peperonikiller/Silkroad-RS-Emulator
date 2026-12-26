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
    await assert.rejects(game.write("profile",u,{id:2147483647,listed:true,featured:true,motto:"test"}),{status:404});
    const {id}=await game.write("thread",u,{board:"general",title:"QA topic",body:"QA body"});
    await assert.rejects(game.write("moderate",u,{action:"lock",id}),{status:403});
    await game.write("moderate",{...u,admin:true},{action:"lock",id});
    await assert.rejects(game.write("reply",u,{id,body:"later"}),{status:409});
    await game.write("moderate",{...u,admin:true},{action:"hide",id});
    await assert.rejects(game.read("topic",u,new URLSearchParams({id})),{status:404});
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
    await call("login",{email:address,password:next});
    assert.equal((await api.current(req,true)).id,u.id);
});
