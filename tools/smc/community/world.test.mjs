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
test("public events keep the displayed prizes and timers without agent diagnostics",async()=>{
    const sampled=Date.now(),internal="operator-only";
    const report={sampled,internal,uniques:[{id:12,alive:1,killer:"Example",internal}],
        seasonal:{error:internal,revision:internal,snowflakeGoal:500,events:[{key:"winter",start:sampled,internal}]},
        carnival:{gifts:[[{item:"Sample",internal}]],chances:[0.5],internal}};
    const game=world({query:async()=>({rows:[{}]})},1,async()=>live(),{call:async()=>[200,report]});
    const out=(await game.read("world",null,new URLSearchParams())).report;
    assert.equal(out.jobs,null);
    assert.equal(out.uniques[0].killer,"Example");
    assert.equal(out.seasonal.events[0].key,"winter");
    assert.equal(out.seasonal.snowflakeGoal,500);
    assert.equal(out.carnival.gifts[0][0].item,"Sample");
    assert.ok(!JSON.stringify(out).includes(internal));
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

test("forum search finds visible reply pages, respects scope, boards, status and moderation",{skip:!url},async t=>{
    assert.equal(new URL(url).hostname,"127.0.0.1");
    assert.match(new URL(url).pathname,/^\/(?:rr_|test_|qa_)/);
    const db=new pg.Client({connectionString:url});
    await db.connect();
    t.after(async()=>{await db.query("ROLLBACK");await db.end()});
    await db.query("BEGIN");
    await db.query("SET LOCAL ROLE rusty_website");
    const game=world(db,1,async()=>null);
    const find=(search,params={},u=null)=>game.read("topics",u,new URLSearchParams({search,...params}));
    const add=async board=>(await db.query("INSERT INTO road_topics(board,title,body) VALUES ($1,'Silver caravan','Hidden dunes') RETURNING id",[board])).rows[0].id;
    const id=await add("bugs"),staff=await add("staff"),archived=await add("general");
    await db.query("UPDATE road_topics SET hidden=true WHERE id=$1",[archived]);
    await db.query("INSERT INTO road_replies(topic_id,body) VALUES ($1,'Secretsentinel')",[id]);
    await db.query("UPDATE road_replies SET hidden=true WHERE topic_id=$1",[id]);
    await db.query("INSERT INTO road_replies(topic_id,body) SELECT $1,'Filler' FROM generate_series(1,20)",[id]);
    const reply=(await db.query("INSERT INTO road_replies(topic_id,body) VALUES ($1,'found 100%_ Amber wagon'),($1,'Amber wagon again') RETURNING id",[id])).rows[0];
    const results=await find("aMBer wagon");
    assert.equal(results.length,1);
    assert.equal(results[0].match_reply,reply.id);
    assert.equal(results[0].match_page,1);
    assert.match(results[0].match_text,/100%_/);
    assert.equal((await find("100%_",{scope:"posts"})).length,1);
    assert.equal((await find("Amber",{scope:"title"})).length,0);
    assert.equal((await find("Silver",{scope:"title"})).length,1);
    assert.equal((await find("dunes",{scope:"posts"})).length,1);
    assert.ok((await find("Former traveler",{scope:"author"})).some(x=>x.id===id));
    assert.equal((await find("Secretsentinel")).length,0);
    assert.equal((await find("Silver",{board:"bugs",status:"Open"})).length,1);
    assert.equal((await find("Silver",{board:"bugs",status:"Fixed"})).length,0);
    assert.equal((await find("Silver",{saved:String(staff)})).length,0);
    await assert.rejects(find("Silver",{board:"staff"}),{status:404});
    assert.equal((await find("Silver",{board:"staff"},{admin:true}))[0].id,staff);
});
