import test from "node:test";
import assert from "node:assert/strict";
import {randomUUID} from "node:crypto";
import pg from "pg";
import {store} from "./mall.mjs";
import {scanSubscriptions,creditSubscribers,supporterView} from "./supporters.mjs";

const listing="123456789012345678",role="123456789012345679";
const roles=[{id:role,name:"Supporter",managed:true,tags:{subscription_listing_id:listing}},
    {id:"manual",name:"Supporter"},{id:"boost",managed:true,tags:{premium_subscriber:null}}];
const member=(id,...roles)=>({user:{id:String(200000000000000000n+BigInt(id)),username:"User"+id},roles});

test("complete subscription scans exclude manual roles, boosters, bots and pending members",async()=>{
    const first=Array.from({length:1000},(_,i)=>member(i,"manual","boost"));
    first[2]=member(2,role);
    first[3]=member(3,role);first[3].user.bot=true;
    first[4]={...member(4,role),pending:true};
    const scan=await scanSubscriptions(roles,async after=>{
        if(after==="0")return first;
        assert.equal(after,first.at(-1).user.id);
        return [member(1000,role)];
    });
    assert.deepEqual(scan.members.map(m=>m.name),["User2","User1000"]);
    assert.deepEqual(scan.tiers.map(t=>t.id),[listing]);
    assert.deepEqual((await scanSubscriptions(roles.slice(1),assert.fail)).members,[]);
    await assert.rejects(scanSubscriptions(roles,async after=>{if(after==="0")return first;throw Error("offline")}),/offline/);
});

test("supporter reads and reward changes are admin-only and reject unknown tiers",async()=>{
    const db={query:assert.fail};
    await assert.rejects(supporterView(db,null,null),{status:403});
    await assert.rejects(supporterView(db,{id:2},null),{status:403});
    const shop=store(db,1);
    const b={op:"supporter_rate",units:250,listing,premium:true,request:randomUUID()};
    await assert.rejects(shop.apply({id:1},b,true),{status:403});
    await assert.rejects(shop.apply({id:1,admin:true},b,false),{status:403});
    await assert.rejects(shop.apply({id:1,admin:true},b,true),{status:409});
    await assert.rejects(shop.apply({id:1,admin:true},{...b,premium:false},true),{status:400});
});

const url=process.env.SILKROAD_MALL_TEST_DATABASE;
test("monthly receipts survive relinks, duplicate scans and rate edits, hourly currency follows the setting",{skip:!url},async()=>{
    assert.equal(new URL(url).hostname,"127.0.0.1");
    assert.match(new URL(url).pathname,/^\/(?:rr_|test_|qa_)/);
    const db=new pg.Client({connectionString:url});
    await db.connect();
    const run=(sql,args)=>db.query(sql,args);
    const one=async(sql,args)=>(await run(sql,args)).rows[0];
    try{
        await run("BEGIN");
        const ids=[];
        for(const i of [1,2]){
            const name="qa"+randomUUID().slice(0,9),email=name+"@example.invalid";
            const {id}=await one("INSERT INTO users(username,password,email) VALUES($1,'test',$2) RETURNING id",[name,email]);
            await run("INSERT INTO road_accounts(user_id,email,is_admin) VALUES($1,$2,$3)",[id,email,i===1]);
            ids.push(id);
        }
        const [id,other]=ids,admin={id,admin:true};
        const scan=await scanSubscriptions(roles,async()=>[member(1,role),member(2,role)]);
        const [a,b]=scan.members;
        const shop=store(db,1,()=>scan);
        const set=(units,tier=listing)=>shop.apply(admin,{op:"supporter_rate",units,premium:true,listing:tier,request:randomUUID()},true);
        const link=(id,discord)=>run("INSERT INTO road_discord(user_id,discord_id) VALUES($1,$2)",[id,discord]);
        await link(id,a.id);
        await run("SET LOCAL ROLE rusty_website");
        await set(250,"");
        await creditSubscribers(db,scan);
        await set(250);
        await creditSubscribers(db,{...scan,observed:new Date(0)});
        await creditSubscribers(db,{...scan,members:[]});
        assert.equal((await shop.view(admin,true)).premium,0);
        await creditSubscribers(db,scan);
        await set(251);
        await creditSubscribers(db,scan);
        assert.equal((await shop.view(admin,true)).premium,250);
        const view=await supporterView(db,admin,scan);
        assert.equal(view.members[0].units,250);
        assert.equal(view.members[1].username,null);
        assert.equal((await supporterView(db,admin,null)).observed,null);
        await run("RESET ROLE");
        await run("DELETE FROM road_discord WHERE user_id=$1",[id]);
        await link(id,b.id);await link(other,a.id);
        await run("SET LOCAL ROLE rusty_website");
        await creditSubscribers(db,scan);
        assert.equal((await shop.view(admin,true)).premium,250);
        assert.equal((await shop.view({id:other},false)).premium,0);
        for(const premium of [false,true]){
            await shop.apply(admin,{op:"rate",premium,units:10,request:randomUUID()},true);
            await run("RESET ROLE");
            await run("UPDATE silk_wallet SET seconds=3599,last_tick=999 WHERE user_id=$1",[id]);
            await run("SELECT silk_online(ARRAY[$1,$1]::integer[],1000)",[id]);
            assert.equal((await one("SELECT premium FROM silk_journal WHERE account=$1 AND reason='hour' ORDER BY id DESC LIMIT 1",[id])).premium,premium);
            await run("SET LOCAL ROLE rusty_website");
            const w=await shop.view(admin,true);
            assert.equal(w.hourly_premium,premium);
            assert.equal(w.normal,10);
            assert.equal(w.premium,premium?260:250);
        }
        await run("RESET ROLE");
        await run("UPDATE road_supporter_credit SET period=period-interval '1 month' WHERE account=$1",[id]);
        await run("SET LOCAL ROLE rusty_website");
        await set(0);
        await creditSubscribers(db,scan);
        assert.equal((await shop.view(admin,true)).premium,260);
        await set(250);
        await creditSubscribers(db,scan);
        assert.equal((await shop.view(admin,true)).premium,510);
        assert.equal((await shop.view({id:other},false)).premium,250);
        assert.equal((await one("SELECT has_table_privilege(current_user,'silk_wallet','UPDATE') AS allowed")).allowed,false);
    }finally{await run("ROLLBACK");await db.end()}
});
