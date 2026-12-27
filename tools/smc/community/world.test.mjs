import test from "node:test";
import assert from "node:assert/strict";
import pg from "pg";
import {world} from "./world.mjs";

const live=()=>({checked:Date.now(),gateway:true,agent:true,database:true,
    rpc:{healthy:true,accepting:true,sessions:4,world:{quests:{normal:{available:21}}}}});

test("public world hides unavailable and stale reports and exposes anonymous population only",async()=>{
    const query=async()=>({rows:[{characters:9}]});
    let report={sampled:Date.now()-60000,uniques:[]};
    const game=world({query},1,async()=>live(),{call:async()=>[200,report]});
    game.sample({...live(),private:"unpublished"});
    game.sample(live());
    const data=await game.read("world",null,new URLSearchParams());
    assert.equal(data.report,null);
    assert.equal(data.stats.quests,21);
    assert.equal(data.samples.length,1);
    assert.deepEqual(Object.keys(data.samples[0]),["time","count"]);
    const offline=world({query},1,async()=>null,{call(){assert.fail()}});
    assert.equal((await offline.read("world",null,new URLSearchParams())).report,null);
});
const url=process.env.RUSTY_PORTAL_TEST_DATABASE;
test("public world counts are readable under the website role",{skip:!url},async t=>{
    assert.equal(new URL(url).hostname,"127.0.0.1");
    assert.match(new URL(url).pathname,/^\/(?:rr_|test_|qa_)/);
    const db=new pg.Client({connectionString:url});
    await db.connect();
    t.after(()=>db.end());
    await db.query("SET ROLE rusty_website");
    const game=world(db,1,async()=>live(),{call:async()=>[200,{sampled:Date.now(),uniques:[],jobs:[]}]});
    const data=await game.read("world",null,new URLSearchParams());
    assert.ok(Number.isInteger(data.stats.members));
    assert.ok(Number.isInteger(data.stats.characters));
    assert.deepEqual(data.report.uniques,[]);
    assert.equal(data.stats.players,4);
});
