import {adminHistory} from "./history.mjs";
import {test} from "node:test";
import assert from "node:assert/strict";
import pg from "pg";
import {randomUUID} from "node:crypto";
import {gameShop} from "./game-shop.mjs";
import {store} from "./mall.mjs";

test("Silk endpoints require an account and refuse unauthorized grants",async()=>{
    const mall=store({query(){throw Error("unexpected query")}},1);
    await assert.rejects(mall.view(null,false),{status:401});
    await assert.rejects(mall.view({id:1},true),{status:403});
    await assert.rejects(mall.apply({id:1},{op:"grant"},true),{status:403});
    await assert.rejects(mall.apply({id:1},{op:"rate"},false),{status:403});
    await assert.rejects(mall.apply({id:1},{op:"purchase",request:randomUUID(),units:-2,premium:false},false),{status:400});
    await assert.rejects(mall.gate(new URLSearchParams("jid=1&key=invalid"),{}),{status:400});
});
const url=process.env.SILKROAD_MALL_TEST_DATABASE;
test("disposable world, real listings, rate, grants, repeat orders, chest rollback and F10",{skip:!url},async()=>{
    const db=new pg.Client({connectionString:url});
    await db.connect();
    const run=(sql,args)=>db.query(sql,args);
    const first=async(sql,args)=>(await run(sql,args)).rows[0];
    try{
        await run("BEGIN");
        const actor=await first("SELECT a.user_id id,c.charname target,c.id cid,c.server_id server FROM road_accounts a JOIN characters c ON c.user_id=a.user_id WHERE is_admin AND c.deletion_end IS NULL LIMIT 1");
        const {id,target,cid,server}=actor;
        const admin={id,admin:true},user={id};
        const shop=store(db,server);
        await run("DELETE FROM silk_wallet WHERE user_id=$1",[id]);
        await run("DELETE FROM account_item_chest WHERE user_id=$1",[id]);
        const token="Z".repeat(30);
        const ticket=await first("INSERT INTO user_item_mall(user_id,character_id,server_id,key,expiry) VALUES($1,$2,$3,$4,now()+interval '1 minute') RETURNING id",[id,cid,server,token]);
        await run("SET LOCAL ROLE rusty_website");
        const query=new URLSearchParams({jid:String(ticket.id),key:token});
        await shop.gate(query,{writeHead(status,h){assert.equal(status,303);assert.equal(h.Location,"/community/game-shop")},end(){}},gameShop("example.org",()=>{}));
        await assert.rejects(shop.gate(query,{}),{status:403});
        const act=(op,premium,units,o={})=>({op,premium,units,request:randomUUID(),...o});
        const grant=act("grant",false,10000,{target});
        await shop.apply(admin,grant,true);
        await assert.rejects(shop.apply(admin,grant,true),{status:409});
        await shop.apply(admin,act("rate",true,13),true);
        const history=adminHistory(db,server);
        await assert.rejects(history.read(user,new URLSearchParams()),{status:403});
        await assert.rejects(history.read(null,new URLSearchParams()),{status:403});
        await history.record({...admin,username:"TestOperator"},"Game settings saved","EXP Rate · 1 → 3");
        const all=(await history.read(admin,new URLSearchParams())).entries;
        assert.ok(all.some(x=>x.operator_name==="TestOperator"&&x.subject==="EXP Rate · 1 → 3"));
        const queryLarge=new URLSearchParams("large=1");
        const recent=(await history.read(admin,queryLarge)).entries;
        assert.ok(recent.every(x=>x.flagged));
        assert.ok(recent.some(x=>x.kind==="Hourly Silk rate"&&Number(x.silk)===13));
        assert.ok(recent.some(x=>x.kind==="Normal Silk"&&Number(x.silk)===10000&&x.subject===target&&x.operator_name));
        assert.equal((await first("SELECT has_table_privilege(current_user,'road_admin_action','DELETE') AS allowed")).allowed,false);
        const request=randomUUID();
        await history.prepare(admin,{id:cid,request});
        await assert.rejects(history.prepare(admin,{id:cid,request}),{status:409});
        await run("RESET ROLE");
        await run(`INSERT INTO smc_player_actions(request_id,created_at,server_id,character_id,old_level,new_level,old_sp,new_sp,old_gold,new_gold)
            VALUES($1,clock_timestamp(),$2,$3,90,89,0,100,20000000,10000000)`,[request,server,cid]);
        await run("SET LOCAL ROLE rusty_website");
        const receipt=(await history.read(admin,queryLarge)).entries.find(x=>x.ref==="p"+request);
        assert.ok(receipt?.operator_name&&receipt.subject===target&&receipt.flagged);
        await run("RESET ROLE");
        await run("SELECT silk_online(ARRAY[$1,$1]::int[],t) FROM generate_series(1000,4600) AS t",[id]);
        await run("SELECT silk_online(ARRAY[$1]::int[],t) FROM unnest(ARRAY[4600,4599,6000]) AS t",[id]);
        await run("SET LOCAL ROLE rusty_website");
        const w=await shop.view(user,false);
        assert.equal(w.normal,10000);assert.equal(w.premium,13);assert.equal(w.seconds,0);
        assert.ok(w.offers.length>0);
        const buy=o=>act("purchase",o.premium,o.price,{id:o.id,ref:o.ref});
        const normal=w.offers.find(o=>!o.premium),premium=w.offers.find(o=>o.premium&&o.price>13);
        await assert.rejects(shop.apply(user,buy(premium),false),/Insufficient/);
        await assert.rejects(shop.apply(user,{...buy(normal),units:normal.price+1},false),/changed/);
        const order=buy(normal);
        await shop.apply(user,order,false);
        await assert.rejects(shop.apply(user,order,false),/Already/);
        await shop.apply(admin,act("grant",true,premium.price,{target}),true);
        await shop.apply(user,buy(premium),false);
        await run("RESET ROLE");
        assert.deepEqual((await run("SELECT item_ref_id ref,amount,source_type source FROM account_item_chest WHERE user_id=$1 ORDER BY id",[id])).rows,
            [normal,premium].map(o=>({ref:o.ref,amount:o.amount,source:1})));
        await run("INSERT INTO account_item_chest(user_id,item_ref_id,item_code) SELECT $1,$2,'qa' FROM generate_series(1,98)",[id,normal.ref]);
        await run("SET LOCAL ROLE rusty_website");
        await run("SAVEPOINT full_chest");
        await assert.rejects(shop.apply(user,buy(normal),false),/Chest/);
        await run("ROLLBACK TO SAVEPOINT full_chest");
        const ending=await shop.view(user,false);
        assert.equal(ending.normal,10000-normal.price);assert.equal(ending.premium,13);
    }finally{await run("ROLLBACK");await db.end()}
});

test("native F10 has no scripts and requires a matching, live portal session and one-use confirmation",async()=>{
    const native=gameShop("example.org",()=>{});
    let cookie,body,status,valid=true,orders=0;
    const res={writeHead(n,h){status=n;if(h["Set-Cookie"])cookie=h["Set-Cookie"].split(";")[0]},end(html){body=html}};
    const mall={view:async()=>({normal:8,premium:0,offers:[{id:2,ref:3,tab:"MALL_PET",title:"<script>Fox",code:"FOX",amount:1,premium:false,price:4}]}),
        async apply(u,o){assert.equal(u.id,3);assert.equal(o.units,4);orders++}};
    native.open(3,res);
    const visit=async(query="",csrf)=>{
        const req={headers:{cookie,"content-type":"application/x-www-form-urlencoded"},method:csrf?"POST":"GET",
            async *[Symbol.asyncIterator](){yield "csrf="+csrf}};
        await native.handle(req,res,new URLSearchParams(query),mall);
        return status;
    };
    assert.equal(await visit("review=2"),200);
    assert.doesNotMatch(body,/<script|site\.js|Confirm purchase/i);
    assert.match(body,/&#60;script&#62;Fox/);
    const code=body.match(/<strong>(\d{8})<\/strong>/)[1];
    assert.throws(()=>native.pair({id:4},code,()=>true),{status:403});
    native.pair({id:3},code,()=>valid);
    assert.throws(()=>native.pair({id:3},code,()=>true),{status:403});
    await visit("review=2");
    const csrf=body.match(/name="csrf" value="([a-f0-9]+)"/)[1];
    assert.equal(await visit("","invalid"),403);
    assert.equal(await visit("",csrf),200);
    assert.equal(await visit("",csrf),403);
    assert.equal(orders,1);
    valid=false;
    assert.equal(await visit(),403);
    cookie="";
    assert.equal(await visit(),403);
});
