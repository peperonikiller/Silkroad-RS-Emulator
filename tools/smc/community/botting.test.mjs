import test from "node:test";
import assert from "node:assert/strict";
import {readFile} from "node:fs/promises";
import pg from "pg";
import {runInNewContext} from "node:vm";
import {botting,defaults,validate,mapOwner,characterRequest,checkGoods,outdoorTile,checkChat,dungeonTile} from "./botting.mjs";

test("training actions derive ownership from the session and reject forged values",()=>{
    const u={id:1}, b={id:2,op:"mastery",target:257,owner:3,version:"10",cost:0};
    assert.deepEqual(characterRequest(u,b),{owner:1,character:2,op:"mastery",target:257,version:"10"});
    for(const patch of [{id:-1},{op:"gm"},{target:0},{target:1.5},{version:null},{op:"launch"}])
        assert.throws(()=>characterRequest(u,{...b,...patch}));
    assert.throws(()=>characterRequest(null,b));
    assert.equal(validate({}).autoStat,"off");
    assert.throws(()=>validate({autoStat:"other"}));
    assert.equal(validate({autoStat:"str"}).autoStat,"str");
    assert.ok(outdoorTile({owned:true},26000));
    assert.ok(!outdoorTile({owned:true},65535));
});

test("portal chat validates the session, channels, recipient and send sequence",()=>{
    const session="a".repeat(32), send={channel:"Whisper",text:" hello ",recipient:"Friend",sequence:1};
    assert.deepEqual(checkChat({session,send}),{...send,text:"hello"});
    assert.equal(checkChat({session}),null);
    assert.throws(()=>checkChat({session:"",send}));
    for(const bad of [{channel:"GM"},{recipient:" "},{recipient:"朋".repeat(11)},{recipient:"A\nB"},{text:"hey\u007f"},{sequence:0},{channel:"Log"},{text:" .admin"},{text:"/x"},{channel:"Global",text:"x".repeat(101)}])
        assert.throws(()=>checkChat({session,send:{...send,...bad}}));
});

test("bounded private tiles and remote travel consent",()=>{
    const tile=q=>dungeonTile(new URLSearchParams(q));
    assert.equal(tile("map=2005&x=127&y=131"),"2005-127-131.png");
    for(const q of ["map=../&x=127&y=130","map=2099&x=127&y=131","map=2005&x=0&y=131"])assert.equal(tile(q),null);
    assert.equal(validate({}).allowKeys,false);
    assert.equal(validate({townGates:true,goldReserve:25000}).goldReserve,25000);
    for(const s of [{allowKeys:1},{townGates:"yes"},{goldReserve:-1},{goldReserve:0.2},{destination:"dungeon"},{destination:"world"}])
        assert.throws(()=>validate(s));
});

test("web potions require assigned items, real switches and safe thresholds",()=>{
    const hpPotion={checked:true,item:7,percent:60};
    assert.equal(validate({hpPotion}).hpPotion.item,7);
    for(const invalid of [{item:0},{item:-1},{item:1.2},{percent:30},{percent:101},{checked:"false"},{qty:1}])
        assert.throws(()=>validate({hpPotion:{...hpPotion,...invalid}}));
    assert.throws(()=>validate({mpPotion:hpPotion,minMp:70}));
    assert.equal(validate({}).mpPotion.checked,false);
});

test("hunt settings reject invalid plans and mode injection",()=>{
    assert.deepEqual(validate(defaults),defaults);
    for(const bad of [{offline:true},{ranks:[]},{minutes:481},{offlinePotions:"yes"},{pace:1},{loot:"allow"},
        {radius:101},{skills:[0]},{attack:"custom"},{monsters:[3],exclude:[3]},{ranks:[2]},{items:[3,3]},{sellIds:[0]},{sellIds:[1,1]},{sellIds:["1"]},{sellIds:Array.from({length:101},(_,i)=>i+1)}])
        assert.throws(()=>validate(bad));
});

test("botting owner, agent and PLUS contract", {skip:!process.env.BOTTING_TEST_URL},async()=>{
    const c=new pg.Client({connectionString:process.env.BOTTING_TEST_URL});
    await c.connect();
    try{
        await c.query("BEGIN");
        await c.query("CREATE TEMP TABLE characters(id int primary key,user_id int,server_id int,charname text,level smallint,character_type int,deletion_end timestamp)");
        await c.query("CREATE TEMP TABLE smc_item_lookup(server_id int,item_id int,name text)");
        await c.query("INSERT INTO smc_item_lookup VALUES (1,23,'Test arrows')");
        await c.query("GRANT SELECT ON characters,smc_item_lookup TO rusty_website");
        const sql=await readFile(new URL("../../../migrations/20261231210000_character_hunt.sql",import.meta.url),"utf8");
        await c.query(sql.replace("CREATE TABLE character_hunt","CREATE TEMP TABLE character_hunt"));
        await c.query("INSERT INTO characters VALUES (1,10,1,'Hunter',10,1907,NULL),(2,12,1,'Other',12,1907,NULL),(3,10,1,'Deleted',10,1907,now())");
        const rust=await readFile(new URL("../../../silkroad-agent/src/game/macro_settings/hunt.rs",import.meta.url),"utf8");
        const pulse=rust.match(/const PULSE: &str = "([^"]+)"/)[1];
        const key="a".repeat(32);
        const report=async(seq,plusUntil,uid=10,extra={})=>{
            await c.query("RESET ROLE");
            const result=await c.query(pulse,[[1],[uid],[key],[JSON.stringify({active:false,seq,plusUntil,town:true,...extra})],1]);
            await c.query("SET LOCAL ROLE rusty_website");
            return result.rows;
        };
        const request=(op,opts={})=>botting(c,1,{id:10},{op,id:1,...opts});
        await c.query("SET LOCAL ROLE rusty_website");
        assert.equal((await request("view")).revision,0);
        await assert.rejects(request("view",{id:2}));
        await assert.rejects(request("view",{id:3}));
        assert.deepEqual(await mapOwner(c,1,{id:10},1),{owned:true});
        await assert.rejects(mapOwner(c,1,{id:10},2));
        await assert.rejects(mapOwner(c,1,{id:10},3));
        const save={revision:0,settings:{...defaults,training:[6000,800],destination:"world"}};
        await assert.rejects(request("save",{...save,id:2}));
        await request("save",save);
        await assert.rejects(request("save",save));
        const start={revision:1,session:key,command:0};
        await assert.rejects(request("start",start));
        assert.equal((await report(0,null,12)).length,0);
        const progress={level:11,current:25,required:100,capped:false,etaSeconds:null};
        await report(0,null,10,{stats:{xp:200,progress}});
        assert.deepEqual((await request("view")).status.stats,{xp:200,progress});
        await assert.rejects(request("offline",start));
        await assert.rejects(request("start",{...start,session:"b".repeat(32)}));
        await request("start",start);
        await assert.rejects(request("start",start));
        assert.equal((await report(1,null))[0].run_session,key);
        await assert.rejects(request("stop",{session:key,command:0}),{status:409});
        await assert.rejects(request("stop",{session:"b".repeat(32),command:1}),{status:409});
        await assert.rejects(request("stop",{session:null,command:1}),{status:409});
        await assert.rejects(request("stop"),{status:400});
        assert.equal((await request("view")).command,1);
        await request("stop",{session:key,command:1});
        await assert.rejects(request("stop",{session:key,command:1}),{status:409});
        assert.equal((await report(2,1))[0].run_session,null);
        await assert.rejects(request("offline",{...start,command:2}));
        await report(2,Date.now()+60000);
        assert.equal((await request("view")).plus,true);
        await request("offline",{...start,command:2});
        const [row]=await report(3,Date.now()+60000);
        assert.equal(row.run_session,key);
        assert.equal(JSON.parse(Object.values(row)[4]).offline,true);
        await request("stop",{session:key,command:3});
        assert.equal((await report(4,null))[0].run_session,null);
        const line={slot:15,token:key,amount:2,price:3000};
        const stall={title:"Potions",offline:true,goods:[line]};
        await request("stall",{...start,command:4,stall});
        await assert.rejects(request("save",{revision:1,settings:defaults}));
        const [order]=await report(5,null);
        assert.deepEqual(JSON.parse(Object.values(order)[4]).webStall,stall);
        assert.equal((await request("view")).settings.webStall,undefined);
        await request("stop",{session:key,command:5});
        assert.equal(JSON.parse(Object.values((await report(6,null))[0])[4]).webStall,undefined);
        for(const goods of [[],[line,line],[{...line,price:-5}],[{...line,amount:1.2}],[{...line,token:"foo"}]])
            assert.throws(()=>checkGoods({...stall,goods}));
        await request("save",{revision:1,settings:{training:[6444,1059],hpPotion:{checked:true,item:7,percent:65},sellIds:[23,42],supply:{...defaults.supply,enabled:true,hpQty:50}}});
        assert.deepEqual((await request("view")).settings.training,[6444,1059]);
        assert.equal((await request("view")).settings.hpPotion.percent,65);
        assert.deepEqual((await request("view")).settings.sellIds,[23,42]);
        assert.equal((await request("view")).saleNames[23],"Test arrows");
        await report(6,Date.now()+60000);
        await assert.rejects(request("offline",{...start,revision:2,command:6}));
        const sales={...start,revision:2,command:6};
        await assert.rejects(request("start",sales));
        await assert.rejects(request("start",{...sales,confirmFinalSales:"true"}));
        await request("start",{...sales,confirmFinalSales:true});
        await assert.rejects(request("start",{...sales,confirmFinalSales:true}));
        await request("stop",{session:key,command:7});
        const cave={town:false,dungeon:true,dungeonKey:"32775:3"};
        const command={...sales,command:8,dungeonKey:cave.dungeonKey};
        await report(8,null,10,cave);
        await assert.rejects(request("offline",command));
        await assert.rejects(request("start",{...command,dungeonKey:"32775:4"}));
        await assert.rejects(request("start",{...command,dungeonKey:null,confirmFinalSales:true}));
        await request("start",command);
        const [pulseRow]=await report(9,null,10,cave);
        assert.equal(JSON.parse(Object.values(pulseRow)[4]).webDungeon,cave.dungeonKey);
        const saved=(await request("view")).settings;
        assert.equal(saved.webDungeon,undefined);
        assert.equal(saved.supply.enabled,true);
        await request("stop",{session:key,command:9});
        await report(10,Date.now()+60000,10,cave);
        await assert.rejects(request("offline",{...command,command:10}));
        await request("save",{revision:2,settings:{...saved,destination:"dungeon",dungeonTraining:{region:32775,point:[10,20],height:3}}});
        await request("offline",{...command,revision:3,command:10});
        await request("stop",{session:key,command:11});
        await report(12,Date.now()+60000);
        await assert.rejects(request("start",{...command,command:12}));
        await assert.rejects(request("start",{...sales,command:12}));
        await assert.rejects(c.query("UPDATE character_hunt SET status='{}'"));
    }finally{await c.query("ROLLBACK");await c.end()}
});
test("online supply loop and pickup exclusions are explicit and bounded",()=>{
    const all=["alchemy","ammo","equipment","tokens","gold","elixirs","event"];
    assert.deepEqual(validate({skipLoot:all}).skipLoot,all);
    for(const skipLoot of [["gold","gold"],["unknown"],1])assert.throws(()=>validate({skipLoot}));
    const enabled={...defaults.supply,enabled:true,mpQty:50};
    assert.equal(validate({supply:enabled}).supply.mpQty,50);
    for(const patch of [{pill:55},{arrows:10001},{hpQty:-1},{mpQty:0},{route:"horse"},{route:"warp"}])
        assert.throws(()=>validate({supply:{...enabled,...patch}}));
});

test("planning allows outdoor terrain across tile boundaries for a live outdoor character",()=>{
    const s={region:25000};
    for(const r of [25000,24743,25257,25002,24742])assert.ok(outdoorTile(s,r));
    for(const r of [0,32768,-1,25000.1])assert.ok(!outdoorTile(s,r));
    assert.ok(outdoorTile({region:32775,dungeon:true},25000));
    assert.ok(!outdoorTile(null,25000));
    assert.deepEqual(validate({training:[6444.4,-521]}).training,[6444.4,-521]);
    for(const training of [[0],["1",2],[0,Infinity],[65535,2],[1,-30000],{x:1,y:2}])assert.throws(()=>validate({training}));
});

test("dungeon centers stay separate from outdoor settings and command metadata",()=>{
    const d={region:32775,point:[-125.5,62.4],height:-240};
    const v=validate({training:[100,50],dungeonTraining:d});
    assert.deepEqual(v.dungeonTraining,d);
    assert.deepEqual(v.training,[100,50]);
    for(const patch of [{region:25000},{region:32800},{point:[0]},{point:[5000,2]},{height:NaN},{copy:1}])
        assert.throws(()=>validate({dungeonTraining:{...d,...patch}}));
    assert.throws(()=>validate({webDungeon:"32775:1"}));
});

test("level XP stays distinct from session gains and stale estimates disappear",async()=>{
    const script=await readFile(new URL("./botting.js",import.meta.url),"utf8");
    const progress=runInNewContext(script+"\nroadBot.levelProgress");
    const p={level:72,current:250,required:1000,capped:false,etaSeconds:3600};
    const s={active:true,offline:true,stats:{xp:9000,progress:p}};
    assert.equal(progress(s,String).percent,25);
    assert.equal(progress(s,String).detail,"250 / 1000 XP");
    assert.equal(progress(s,String).eta,"Time to level ≈ 1h 0m");
    p.etaSeconds=45;
    assert.equal(progress(s,String).eta,"Time to level ≈ <1 min");
    s.active=false;
    assert.equal(progress(s,String).eta,"");
    s.active=true;
    p.etaSeconds=null;
    assert.equal(progress(s,String).eta,"Time to level —");
    p.required=null;
    assert.equal(progress(s,String).text,"—");
    p.capped=true;
    assert.equal(progress(s,String).text,"MAX");
    assert.equal(progress(s,String).eta,"");
    assert.equal(progress(null,String).eta,"");
    assert.equal(progress({stats:{xp:1}},String).text,"—");
});
