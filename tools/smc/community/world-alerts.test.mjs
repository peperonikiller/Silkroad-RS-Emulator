import test from "node:test";
import assert from "node:assert/strict";
import pg from "pg";
import {randomBytes} from "node:crypto";
import {readFileSync} from "node:fs";
import {worldAlerts,saleAlerts,command} from "./discord-bot.mjs";
import {world} from "./world.mjs";

test("World alerts require a transition or a fresh kill. Missing samples cannot invent defeats.",async()=>{
    const t=Date.UTC(2027,0,1,18),sent=[];
    let report;
    const poll=worldAlerts({readWorld:async()=>({report}),send:p=>sent.push(p)});
    async function sample(sec,alive,defeated){
        report={sampled:t+sec*1000,uniques:[{id:10,name:"MOB_THE_BOSS",alive,defeated,killer:"@everyone"}]};
        await poll();
    }
    await sample(0,true,t-60000);
    await sample(10,false,t-60000);
    assert.equal(sent.length,0);
    await sample(20,true,t-60000);
    await sample(21,true,t-60000);
    await sample(30,false,t+25000);
    await sample(40,false,t+25000);
    report=null;
    await poll();
    await sample(50,true,t+25000);
    assert.equal(sent.length,2);
    assert.match(sent[0].content,/appeared/);
    assert.match(sent[1].content,/defeated/);
    assert.ok(!sent[1].content.includes("@"));
    assert.deepEqual(sent[1].allowedMentions.parse,[]);
});

test("Seasonal countdowns and Monday leaderboard are deduplicated",async()=>{
    const t=Date.UTC(2027,0,4,12),sent=[];
    let state={},i=0;
    const readWorld=async()=>({report:{sampled:t+1000*i++,uniques:[],seasonal:{events:[
        {name:"Winter",key:"winter",start:t+600000,active:false}]}},stats:{recent:3}});
    const poll=worldAlerts({readWorld,send:p=>sent.push(p),state,save:s=>{state=s},host:"example.org",
        readLeaders:async kind=>kind==="guilds"?[{guild:"Guild"}]:[{name:"Leader"}]});
    await poll();await poll();
    assert.equal(sent.length,2);
    assert.match(sent[0].content,/Winter.*:R>/);
    assert.match(sent[1].content,/Guilds.*Guild/);
    assert.equal(state.week,"2027-01-04");
});

test("New and upgraded websites can read faction membership without premium fields",()=>{
    for(const file of ["provision.mjs","upgrade-grants.sql"]){
        const sql=readFileSync(new URL(file,import.meta.url),"utf8");
        const grant=sql.match(/GRANT\s+SELECT\s*\(([^)]+)\)\s+ON\s+user_servers\s+TO\s+rusty_website\b/i);
        assert.ok(grant,file);
        assert.deepEqual(grant[1].split(",").map(column=>column.trim()).sort(),["job","server_id","user_id"],file);
    }
});

test("Job standings filter server, faction, visibility and pending deletion",async()=>{
    const calls=[];
    const game=world({query:async(sql,args)=>{calls.push({sql,args});return {rows:[]}}},7);
    for(const kind of ["hunters","thieves"])await game.read("ranks",null,new URLSearchParams({kind}));
    assert.deepEqual(calls.map(q=>q.args),[[7,1],[7,2]]);
    for(const {sql} of calls){
        assert.match(sql,/coalesce\(p.listed,true\)/);
        assert.match(sql,/c.deletion_end IS NULL/);
        assert.match(sql,/j.level DESC,j.exp DESC,j.alias/);
        assert.ok(!sql.includes("charname"));
    }
});

test("PvP announces a new signup window and completed matches once, without player records",async()=>{
    let at=Date.UTC(2027,0,1,18),closes=null,recent=[];
    const sent=[];
    const poll=worldAlerts({
        readWorld:async()=>({report:{sampled:at,uniques:[]}}),
        readPvP:()=>({modes:[{id:"solo",name:"Solo"}],report:{at,rows:[{id:"solo",enabled:true,closes}],recent}}),
        send:msg=>sent.push(msg)
    });
    await poll();
    at+=10000;closes="Fri 18:10";
    await poll();
    at+=10000;closes=null;recent=[{mode:"solo",at,totals:[0,0,0]}];
    await poll();
    at+=10000;recent=[{mode:"solo",at,totals:[1,0,5],private:"secret"}];
    await poll();
    at+=10000;
    await poll();
    assert.equal(sent.length,2);
    assert.match(sent[0].content,/registration is open/);
    assert.match(sent[1].content,/1 won, 0 drew, 5 lost/);
    assert.ok(!JSON.stringify(sent).includes("secret"));
});

test("New party listings are throttled and never relay text or names",async()=>{
    const sent=[];
    let sampled=100000,parties=[];
    const poll=worldAlerts({readWorld:async()=>({report:{sampled,parties,uniques:[]}}),send:p=>sent.push(p)});
    await poll();
    parties=[{id:50,min:25,max:40,size:2,limit:8,title:"@everyone",leader:"Private"}];
    sampled+=10000;await poll();
    parties=[...parties,{...parties[0],id:51}];
    sampled+=10000;await poll();
    assert.equal(sent.length,1);
    assert.match(sent[0].content,/Party #50 .*25–40 .*2\/8/);
    assert.doesNotMatch(sent[0].content,/Private|everyone/);
});

test("Sale notifications group only the same recipient and tolerate closed DMs",async()=>{
    const pool={query:async(sql,args)=>{
        assert.deepEqual(args,[3]);
        if(sql.includes("24 hours")||sql.includes("7 days"))return {};
        assert.match(sql,/w.verified/);
        return {rows:["1","1","2"].map(discord_id=>({discord_id}))};
    }};
    const sent=[];
    await saleAlerts({pool,server:3},async(id,p)=>{
        sent.push([id,p.content]);if(id==="1")throw Error("DM closed");
    });
    assert.equal(sent.length,2);
    assert.match(sent[0][1],/2 consignment listings sold/);
    assert.match(sent[1][1],/One consignment listing sold/);
});

const db=process.env.RUSTY_PORTAL_TEST_DATABASE;
test("Guild leadership and sale receipts survive only committed, linked actions",{skip:!db},async()=>{
    const url=new URL(db);
    assert.equal(url.hostname,"127.0.0.1");
    assert.match(url.pathname,/^\/(qa_|test_|rr_)/);
    const pool=new pg.Client({connectionString:db});
    await pool.connect();
    try{
        await pool.query("BEGIN");
        const name="QA"+randomBytes(4).toString("hex"),mail=name.toLowerCase()+"@example.invalid";
        const one=async(sql,args)=>(await pool.query(sql,args)).rows[0].id;
        const uid=await one(`INSERT INTO users(username,password,email) VALUES($1,'!disabled',$2) RETURNING id`,[name,mail]);
        const cid=await one(`INSERT INTO characters(user_id,server_id,charname,race,character_type,scale,level,max_level,
            current_hp,current_mp,sp,gold,x,y,z,region,last_logout)
            VALUES ($1,1,$2,'chinese'::race,1907,68,80,80,300,200,0,0,0,0,0,25000,now()) RETURNING id`,[uid,name]);
        const gid=await one("INSERT INTO local_guild(server_id,name) VALUES(1,$1) RETURNING id",[name]);
        await pool.query("INSERT INTO local_guild_member(character_id,guild_id,grade,rights) VALUES($1,$2,3,31)",[cid,gid]);
        await pool.query("INSERT INTO road_accounts(user_id,email,verified) VALUES($1,$2,TRUE)",[uid,mail]);
        const user={id:"17"+BigInt("0x"+randomBytes(6).toString("hex")).toString().padStart(15,"0")};
        await pool.query("INSERT INTO road_discord(user_id,discord_id) VALUES($1,$2)",[uid,user.id]);
        const services={pool,server:1,host:"example.invalid"};
        async function invoke(commandName){
            let result;
            await command({guildId:"test",channelId:"stats",commandName,user,isChatInputCommand:()=>true,
                deferReply:async()=>{},editReply:async({content})=>{result=content}},
                {guild:"test",stats:"stats"},services);
            return result;
        }
        assert.match(await invoke("recruit"),/seven days/);
        assert.ok((await invoke("guilds")).includes(name));
        await pool.query("UPDATE local_guild_member SET grade=2 WHERE character_id=$1",[cid]);
        assert.ok(!(await invoke("guilds")).includes(name));
        assert.match(await invoke("recruit-stop"),/off/);
        async function sell(){
            const listing=await one(`INSERT INTO consignment_listings(server_id,seller_id,ends_at,category,degree,
                price,deposit,fee,item_obj_id,upgrade_level,amount,magic,advanced,sockets)
                VALUES (1,$1,10,0,1,100,1,1,1,0,1,'{}',0,'{}') RETURNING id`,[cid]);
            await pool.query("UPDATE consignment_listings SET sold=true WHERE id=$1",[listing]);
            await pool.query("DELETE FROM consignment_listings WHERE id=$1",[listing]);
        }
        const sent=[];
        const poll=()=>saleAlerts(services,async(id,msg)=>{if(id===user.id)sent.push(msg.content)});
        await sell();
        assert.match(await invoke("sales"),/enabled/);
        await pool.query("SAVEPOINT before_sale");
        await sell();
        await pool.query("ROLLBACK TO SAVEPOINT before_sale");
        await sell();
        await sell();
        await poll();
        await poll();
        assert.equal(sent.length,1);
        assert.match(sent[0],/2 consignment/);
        await sell();
        await invoke("sales-stop");
        await poll();
        await invoke("sales");
        await sell();
        await pool.query("DELETE FROM road_discord WHERE user_id=$1",[uid]);
        await poll();
        assert.equal(sent.length,1);
    }finally{
        await pool.query("ROLLBACK");
        await pool.end();
    }
});
