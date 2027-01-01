import {adminHistory} from "./history.mjs";
import {test} from "node:test";
import assert from "node:assert/strict";
import pg from "pg";
import {randomUUID,randomBytes} from "node:crypto";
import {gameShop} from "./game-shop.mjs";
import {store} from "./mall.mjs";

test("Silk endpoints require an account and refuse unauthorized grants",async()=>{
    const mall=store({query(){throw Error("unexpected query")}},1);
    await assert.rejects(mall.view(null,false),{status:401});
    await assert.rejects(mall.view({id:1},true),{status:403});
    await assert.rejects(mall.apply({id:1},{op:"grant"},true),{status:403});
    await assert.rejects(mall.apply({id:1},{op:"rate"},false),{status:403});
    for(const afk_minutes of [-1,1.5,1441,null,"5"]){
        await assert.rejects(mall.apply({id:1,admin:true},
            {op:"rate",request:randomUUID(),units:1,premium:false,afk_minutes},true),{status:400});
    }
    await assert.rejects(mall.apply({id:1},{op:"purchase",request:randomUUID(),units:-2,premium:false},false),{status:400});
    const convert={op:"convert",request:randomUUID(),premium:true,units:2};
    await assert.rejects(mall.apply(null,convert,false),{status:401});
    await assert.rejects(mall.apply({id:1,admin:true},convert,true),{status:403});
    for(const bad of [{units:0},{units:-1},{units:0.5},{units:2147483648},{premium:false},{target:"other"},{currency:"normal"}])
        await assert.rejects(mall.apply({id:1},{...convert,...bad},false),{status:400});
    await assert.rejects(mall.gate(new URLSearchParams("jid=1&key=invalid"),{}),{status:400});
});
const url=process.env.SILKROAD_MALL_TEST_DATABASE;
test("disposable world, real listings, rate, grants, repeat orders, chest rollback and F10",{skip:!url},async()=>{
    assert.equal(new URL(url).hostname,"127.0.0.1");
    assert.match(new URL(url).pathname,/^\/(?:rr_|test_|qa_)/);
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
        const token=randomBytes(15).toString("hex");
        const issue=async key=>first("INSERT INTO user_item_mall(user_id,character_id,server_id,key,expiry) VALUES($1,$2,$3,$4,clock_timestamp()+interval '15 seconds') RETURNING id",[id,cid,server,key]);
        const legacy=await issue(token);
        const ticket=await issue("https:"+token);
        const expired=await issue("https:"+token);
        await run("UPDATE user_item_mall SET expiry=clock_timestamp()-interval '1 second' WHERE id=$1",[expired.id]);
        await run("SET LOCAL ROLE rusty_website");
        const query=new URLSearchParams({jid:String(ticket.id),key:token});
        const gate={open(account,player,handle){
            assert.ok(account===id&&player===target);
            this.handle=handle;
        }};
        await assert.rejects(shop.gate(new URLSearchParams({jid:String(legacy.id),key:token}),{},gate),{status:403});
        await assert.rejects(shop.gate(new URLSearchParams({jid:String(ticket.id),key:"a".repeat(30)}),{},gate),{status:403});
        await assert.rejects(shop.gate(new URLSearchParams({jid:String(expired.id),key:token}),{},gate),{status:403});
        await assert.rejects(store(db,server+1).gate(query,{},gate),{status:403});
        await shop.gate(query,{},gate);
        await assert.rejects(shop.gate(query,{},gate),{status:403});
        assert.equal(await shop.live(id,gate.handle),true);
        assert.equal(await shop.live(id+1,gate.handle),false);
        const act=(op,premium,units,o={})=>({op,premium,units,request:randomUUID(),...o});
        const grant=act("grant",false,10000,{target});
        await shop.apply(admin,grant,true);
        await assert.rejects(shop.apply(admin,grant,true),{status:409});
        await shop.apply(admin,act("rate",true,13,{afk_minutes:1}),true);
        // Earlier versions of the form can still change the rate safely.
        await shop.apply(admin,act("rate",true,13),true);
        assert.equal((await shop.view(admin,true)).afk_minutes,1);
        await run("RESET ROLE");
        await run("SAVEPOINT before_idle");
        const sample=(tick,ages)=>run("SELECT silk_online(array_fill($1::int,ARRAY[cardinality($3::int[])]),$2,$3)",[id,tick,ages]);
        const progress=async()=>Number((await shop.view(admin,true)).seconds);
        await sample(100,[0]);
        await sample(101,[59,60]);
        assert.equal(await progress(),1);
        await sample(102,[60]);
        await sample(103,[61]);
        await sample(103,[0]);
        await sample(102,[0]);
        await sample(104,[0]);
        assert.equal(await progress(),1);
        await sample(105,[0,0]);
        assert.equal(await progress(),2);
        await shop.apply(admin,act("rate",false,7,{afk_minutes:0}),true);
        await sample(106,[2147483647]);
        assert.equal(await progress(),3);
        await run("UPDATE silk_wallet SET seconds=3599 WHERE user_id=$1",[id]);
        await sample(107,[2147483647]);
        await sample(107,[2147483647]);
        const paid=await shop.view(admin,true);
        assert.equal(paid.normal,10007);
        assert.equal(paid.seconds,0);
        await run("ROLLBACK TO before_idle");
        await run("SET LOCAL ROLE rusty_website");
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
        await run("SAVEPOINT exchange");
        const convert=act("convert",true,7);
        await assert.rejects(shop.apply(user,convert,false,"expired"),/Reopen F10/);
        await shop.apply(user,convert,false);
        await assert.rejects(shop.apply(user,convert,false),/Already processed/);
        await assert.rejects(shop.apply(user,{...convert,request:randomUUID()},false),/Insufficient Premium/);
        await shop.apply(user,act("convert",true,6),false,gate.handle);
        const converted=await shop.view(user,false);
        assert.deepEqual([converted.premium,converted.normal,converted.seconds],[0,10013,w.seconds]);
        for(const [premium,units] of [[false,1],[true,-1],[true,0]]){
            const row=await first("SELECT road_silk($1,$2,'convert',$3,NULL,$4,$5,NULL,NULL) result",
                [id,server,randomUUID(),premium,units]);
            assert.equal(row.result,"invalid");
        }
        await run("RESET ROLE");
        const journal=await first(`SELECT count(*)::int n,sum(delta)::int net,count(request_id)::int keys
            FROM silk_journal WHERE actor=$1 AND reason='convert' AND at_time>=transaction_timestamp()`,[id]);
        assert.deepEqual(journal,{n:4,net:0,keys:2});
        await run("UPDATE silk_wallet SET normal=2147483647,premium=1 WHERE user_id=$1",[id]);
        await run("SAVEPOINT full_wallet");
        await assert.rejects(shop.apply(user,act("convert",true,1),false),/Balance limit/);
        await run("ROLLBACK TO full_wallet");
        assert.equal((await shop.view(user,false)).premium,1);
        await run("ROLLBACK TO exchange");
        const buy=o=>act("purchase",o.premium,o.price,{id:o.id,ref:o.ref});
        const normal=w.offers.find(o=>!o.premium),premium=w.offers.find(o=>o.premium&&o.price>13);
        await assert.rejects(shop.apply(user,buy(premium),false),/Insufficient/);
        await assert.rejects(shop.apply(user,{...buy(normal),units:normal.price+1},false),/changed/);
        const order=buy(normal);
        await assert.rejects(shop.apply(user,order,false,"invalid"),/Reopen F10/);
        await assert.rejects(shop.apply({id:id+1},order,false,gate.handle),/Reopen F10/);
        // Run production checkout inside a savepoint of this disposable fixture.
        const batch=store({async connect(){return {release(){},query(sql,args){
            return run(({BEGIN:"SAVEPOINT cart",ROLLBACK:"ROLLBACK TO cart",COMMIT:"RELEASE cart"})[sql]||sql,args);
        }}}},server);
        const pack=o=>({...o,...buy(o)});
        const before=await shop.view(user,false);
        await assert.rejects(batch.checkout(id,gate.handle,[pack(normal),pack(premium)]),/Insufficient/);
        assert.equal((await shop.view(user,false)).normal,before.normal);
        await assert.rejects(batch.checkout(id,gate.handle,[pack(normal),{...pack(normal),amount:999999}]),/Contents changed/);
        await run("RESET ROLE");
        assert.equal((await first("SELECT count(*)::int n FROM account_item_chest WHERE user_id=$1",[id])).n,0);
        await run("SAVEPOINT success_cart");
        await run("SET LOCAL ROLE rusty_website");
        await shop.apply(admin,act("grant",true,premium.price,{target}),true);
        const orders=[pack(normal),pack(premium)];
        await batch.checkout(id,gate.handle,orders);
        assert.equal((await shop.view(user,false)).normal,before.normal-normal.price);
        assert.equal((await shop.view(user,false)).premium,before.premium);
        await assert.rejects(batch.checkout(id,gate.handle,orders),/Already/);
        await run("RESET ROLE");
        assert.equal((await first("SELECT count(*)::int n FROM account_item_chest WHERE user_id=$1",[id])).n,2);
        await run("ROLLBACK TO success_cart");
        await run("INSERT INTO account_item_chest(user_id,item_ref_id,item_code) SELECT $1,$2,'qa' FROM generate_series(1,99)",[id,normal.ref]);
        await run("SET LOCAL ROLE rusty_website");
        await assert.rejects(batch.checkout(id,gate.handle,[pack(normal),pack(normal)]),/Collect items/);
        assert.equal((await shop.view(user,false)).normal,before.normal);
        await run("ROLLBACK TO success_cart");
        await run("SET LOCAL ROLE rusty_website");
        await shop.apply(user,order,false,gate.handle);
        await run("RESET ROLE");
        await run("UPDATE user_item_mall SET expiry=clock_timestamp() WHERE id=$1",[ticket.id]);
        await run("SET LOCAL ROLE rusty_website");
        assert.equal(await shop.live(id,gate.handle),false);
        await assert.rejects(shop.apply(user,buy(normal),false,gate.handle),/Reopen F10/);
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

test("F10 signs in only the ticket owner and isolates windows even with shared cookies",async()=>{
    const native=gameShop("example.org",()=>{});
    let body,status,valid=true,orders=0;
    const open=id=>{
        let path,cookie;
        native.open(id,"Test<"+id,"handle"+id,{
            writeHead(n,h){
                assert.equal(n,303);
                path=h.Location;
                assert.match(path,/^\/community\/game-shop\/[a-f0-9]{32}$/);
                assert.ok(h["Set-Cookie"].includes("Path="+path+"; Max-Age=600; HttpOnly; Secure; SameSite=Lax"));
                cookie=h["Set-Cookie"].split(";")[0];
            },end(){}
        });
        return {slot:path.split("/").pop(),cookie};
    };
    const a=open(3),b=open(4);
    const jar=a.cookie+"; "+b.cookie;
    const mall={live:async(id,h)=>valid&&h==="handle"+id,
        view:async u=>({normal:u.id,premium:10,offers:[{id:2,ref:3,tab:"MALL_PET",title:"<script>Fox",code:"FOX",amount:1,premium:false,price:4}]}),
        async apply(u,o,admin,handle){
            assert.equal(u.id,3);assert.equal(handle,"handle3");assert.equal(admin,false);assert.equal(o.units,4);orders++;
        }};
    let query="review=2";
    const visit=async(win,csrf,cookie=jar,origin="https://example.org")=>{
        const req={headers:{cookie,...(origin?{origin}:{}),"content-type":"application/x-www-form-urlencoded"},method:csrf?"POST":"GET",
            async *[Symbol.asyncIterator](){yield "csrf="+csrf+"&id=4&units=0"}};
        await native.handle(req,{writeHead(n){status=n},end(html){body=html}},new URLSearchParams(query),mall,win.slot);
        return status;
    };
    assert.equal(await visit(a,null,b.cookie),403);
    assert.equal(await visit(a,null,""),403);
    assert.equal(await visit(a),200);
    assert.doesNotMatch(body,/<script|site\.js|Approve code|handle3/i);
    assert.match(body,/Test&#60;3/);
    assert.match(body,/&#60;script&#62;Fox/);
    assert.match(body,/Confirm purchase/);
    const csrf=body.match(/name="csrf" value="([a-f0-9]+)"/)[1];
    assert.equal(await visit(b),200);assert.match(body,/Test&#60;4/);
    assert.equal(await visit(b,csrf),403);
    assert.equal(await visit(a,csrf,jar,"https://other.example"),403);
    assert.equal(await visit(a,"invalid"),403);
    assert.equal(await visit(a,csrf,jar,null),200);
    assert.equal(await visit(a,csrf),403);
    assert.equal(orders,1);
    query="convert=1";
    assert.equal(await visit(a),200);
    assert.match(body,/Review exchange/);
    for(const raw of ["-1","0","1.5","11","1e1"]){
        query="convert=1&units="+raw;
        assert.equal(await visit(a),400);
    }
    query="convert=1&units=4";
    assert.equal(await visit(a),200);
    assert.match(body,/6 Premium Silk .* 7 Normal Silk/);
    const token=body.match(/name="csrf" value="([a-f0-9]+)"/)[1];
    assert.equal(await visit(b,token),403);
    mall.apply=async(u,order,admin,handle)=>{
        assert.equal(handle,"handle3");
        assert.deepEqual(order,{op:"convert",request:order.request,units:4,premium:true});
        orders++;
    };
    assert.equal(await visit(a,token),200);
    assert.match(body,/Exchange complete/);
    assert.equal(await visit(a,token),403);
    assert.equal(orders,2);
    open(3);assert.equal(await visit(a),403);
    assert.equal(await visit(b),200);
    valid=false;assert.equal(await visit(b),403);
});
