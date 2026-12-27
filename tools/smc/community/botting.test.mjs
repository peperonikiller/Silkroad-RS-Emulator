import test from "node:test";
import assert from "node:assert/strict";
import {readFile} from "node:fs/promises";
import pg from "pg";
import {botting,defaults,validate} from "./botting.mjs";

test("hunt settings reject invalid plans and mode injection",()=>{
    assert.deepEqual(validate(defaults),defaults);
    for(const bad of [{offline:true},{ranks:[]},{minutes:481},{offlinePotions:"yes"},{pace:1},{loot:"allow"},
        {radius:101},{skills:[0]},{attack:"custom"},{monsters:[3],exclude:[3]},{ranks:[2]},{items:[3,3]}])
        assert.throws(()=>validate(bad));
});

test("botting owner, agent and PLUS contract", {skip:!process.env.BOTTING_TEST_URL},async()=>{
    const c=new pg.Client({connectionString:process.env.BOTTING_TEST_URL});
    await c.connect();
    try{
        await c.query("BEGIN");
        await c.query("CREATE TEMP TABLE characters(id int primary key,user_id int,server_id int,charname text,level smallint,character_type int,deletion_end timestamp)");
        await c.query("GRANT SELECT ON characters TO rusty_website");
        const sql=await readFile(new URL("../../../migrations/20261231210000_character_hunt.sql",import.meta.url),"utf8");
        await c.query(sql.replace("CREATE TABLE character_hunt","CREATE TEMP TABLE character_hunt"));
        await c.query("INSERT INTO characters VALUES (1,10,1,'Hunter',10,1907,NULL),(2,12,1,'Other',12,1907,NULL),(3,10,1,'Deleted',10,1907,now())");
        const rust=await readFile(new URL("../../../silkroad-agent/src/game/macro_settings/hunt.rs",import.meta.url),"utf8");
        const pulse=rust.match(/const PULSE: &str = "([^"]+)"/)[1];
        const key="a".repeat(32);
        const report=async(seq,plusUntil,uid=10)=>{
            await c.query("RESET ROLE");
            const result=await c.query(pulse,[[1],[uid],[key],[JSON.stringify({active:false,seq,plusUntil})],1]);
            await c.query("SET LOCAL ROLE rusty_website");
            return result.rows;
        };
        const request=(op,opts={})=>botting(c,1,{id:10},{op,id:1,...opts});
        await c.query("SET LOCAL ROLE rusty_website");
        assert.equal((await request("view")).revision,0);
        await assert.rejects(request("view",{id:2}));
        await assert.rejects(request("view",{id:3}));
        const save={revision:0,settings:defaults};
        await assert.rejects(request("save",{...save,id:2}));
        await request("save",save);
        await assert.rejects(request("save",save));
        const start={revision:1,session:key,command:0};
        await assert.rejects(request("start",start));
        assert.equal((await report(0,null,12)).length,0);
        await report(0,null);
        await assert.rejects(request("offline",start));
        await assert.rejects(request("start",{...start,session:"b".repeat(32)}));
        await request("start",start);
        await assert.rejects(request("start",start));
        assert.equal((await report(1,null))[0].run_session,key);
        await request("stop");
        assert.equal((await report(2,1))[0].run_session,null);
        await assert.rejects(request("offline",{...start,command:2}));
        await report(2,Date.now()+60000);
        assert.equal((await request("view")).plus,true);
        await request("offline",{...start,command:2});
        const [row]=await report(3,Date.now()+60000);
        assert.equal(row.run_session,key);
        assert.equal(JSON.parse(Object.values(row)[4]).offline,true);
        await request("stop");
        assert.equal((await report(4,null))[0].run_session,null);
        await assert.rejects(c.query("UPDATE character_hunt SET status='{}'"));
    }finally{await c.query("ROLLBACK");await c.end()}
});
