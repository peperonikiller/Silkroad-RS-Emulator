import {test} from "node:test";
import assert from "node:assert/strict";
import {randomUUID} from "node:crypto";
import pg from "pg";
import {magicLamp} from "./lamp.mjs";

test("one-time lamp tickets bind the account and expire on use",async()=>{
    const pool={query:async()=>({rows:["Weapon","Armor","Shield","Accessory",null,null,null].map((room,code)=>({room,code}))})};
    const lamp=magicLamp(pool,1);
    const ticket=await lamp.view(null);
    assert.throws(()=>lamp.consume({id:1},ticket),{status:409});
    const guest=await lamp.view(null);
    lamp.consume(null,guest);
    assert.throws(()=>lamp.consume(null,guest),{status:409});
    await assert.rejects(lamp.order(null,{op:"buy"}),{status:401});
    await assert.rejects(lamp.order({id:1},{op:"grant"}),{status:400});
});

const url=process.env.LAMP_TEST_OWNER;
test("Premium only, one draw per Cleaner, no charge for stale rooms or full chests",{skip:!url},async t=>{
    assert.equal(new URL(url).hostname,"127.0.0.1");
    assert.match(new URL(url).pathname,/^\/qa_lamp/);
    const db=new pg.Pool({connectionString:url});
    t.after(()=>db.end());
    const id=randomUUID().slice(0,8);
    const {rows:[user]}=await db.query("INSERT INTO users(username,password) VALUES($1,'disabled') RETURNING id",["qa"+id]);
    const uid=user.id;
    await db.query("INSERT INTO road_accounts(user_id,email) VALUES($1,$2)",[uid,id+"@example.invalid"]);
    await db.query("INSERT INTO silk_wallet(user_id,normal,premium) VALUES($1,100,10)",[uid]);
    const call=async(op,room=null,key=randomUUID())=>(await db.query(
        "SELECT road_lamp($1,1,$2,$3,$4) AS result",[uid,key,op,room])).rows[0].result;
    const key=randomUUID();
    assert.deepEqual((await Promise.all([call("buy",null,key),call("buy",null,key)])).sort(),["duplicate","ok"]);
    assert.equal(await call("buy"),"funds");
    assert.equal(await call("draw","Invalid"),"offline");
    assert.deepEqual((await Promise.all([call("draw","Shield"),call("draw","Armor")])).sort(),["empty","ok"]);
    assert.deepEqual((await db.query("SELECT normal,premium FROM silk_wallet WHERE user_id=$1",[uid])).rows,[{normal:100,premium:0}]);
    const rewards=await db.query("SELECT source_type,amount FROM account_item_chest WHERE user_id=$1",[uid]);
    assert.deepEqual(rewards.rows,[{source_type:2,amount:1}]);
    await db.query("UPDATE silk_wallet SET premium=10 WHERE user_id=$1",[uid]);
    assert.equal(await call("buy"),"ok");
    await db.query("INSERT INTO account_item_chest(user_id,item_ref_id,item_code) SELECT $1,1,'dummy' FROM generate_series(1,99)",[uid]);
    assert.equal(await call("draw","Weapon"),"full");
    const lamp=magicLamp(db,1);
    const state=await lamp.view(user);
    assert.equal(state.cleaners,1);
    assert.equal(state.history.length,3);
    for(const p of state.rooms)assert.equal(state.common.reduce((a,b)=>a+b.chance,p.chance),100);
});
