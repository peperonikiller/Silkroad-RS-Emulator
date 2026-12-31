import test from "node:test";
import assert from "node:assert/strict";
import bcrypt from "bcryptjs";
import {readFile} from "node:fs/promises";
import pg from "pg";
import {accounts} from "./accounts.mjs";

test("login code changes require the owner, password, and any existing code", {skip:!process.env.RUSTY_PORTAL_TEST_DATABASE},async t=>{
    const pool=new pg.Pool({connectionString:process.env.RUSTY_PORTAL_TEST_DATABASE,max:1});
    t.after(()=>pool.end());
    await pool.query(`CREATE TEMP TABLE users(id int,username text,email text,password text,passcode text);
        CREATE TEMP TABLE road_accounts(user_id int,email text,is_admin bool,verified bool);
        INSERT INTO road_accounts VALUES(1,'member@example.test',false,true)`);
    const current="Example-Pass",email="member@example.test";
    await pool.query("INSERT INTO users VALUES(1,'member',$1,$2,null),(2,'other','other@example.test',$2,null)",[email,await bcrypt.hash(current,4)]);
    await pool.query("GRANT SELECT(id,username,email,password) ON users TO rusty_website; GRANT SELECT ON road_accounts TO rusty_website");
    await pool.query(await readFile(new URL("../../../migrations/20270101000300_website_login_code.sql",import.meta.url),"utf8"));
    await pool.query("SET ROLE rusty_website");
    const service=accounts(pool,{enabled:false});
    const req={headers:{}},res={setHeader(_name,cookie){req.headers.cookie=cookie.split(";")[0]}};
    await service.handle("login",{email,password:current},null,req,res,false);
    const who=()=>service.current(req,false);
    const user=await who();
    assert.equal(user.hasPasscode,false);
    const set=(body,owner=user)=>service.handle("passcode",{current,action:"enable",id:2,...body},owner,req,res,false);
    const code="012345",enable={code,confirm:code};
    await assert.rejects(set(enable,null),{status:401});
    await assert.rejects(set({...enable,current:"wrong"}),{status:401});
    for(const bad of [123456,"","12345","123456789","12 3456","１２３４５６","123456\n","12a3456"]){
        await assert.rejects(set({code:bad,confirm:bad}),{status:400});
    }
    await assert.rejects(set({...enable,confirm:"012344"}),{status:400});
    await set(enable);
    const view=await who();
    assert.equal(view.hasPasscode,true);
    assert.ok(!("password" in view || "passcode" in view));
    const stored=async()=> (await pool.query("SELECT passcode FROM users ORDER BY id")).rows;
    const [first,other]=await stored();
    assert.equal(other.passcode,null);
    assert.ok(await bcrypt.compare(code,first.passcode));
    await assert.rejects(set(enable),{status:409});
    await assert.rejects(set({action:"disable",previous:"012346"}),{status:401});
    const next="00123456";
    await set({action:"change",previous:code,code:next,confirm:next});
    await assert.rejects(set({action:"disable",previous:code}),{status:401});
    await set({action:"disable",previous:next});
    assert.equal((await stored())[0].passcode,null);
    assert.equal((await who()).hasPasscode,false);
});
