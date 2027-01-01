import {test} from "node:test";
import assert from "node:assert/strict";
import {randomUUID} from "node:crypto";
import pg from "pg";
import {magicLamp} from "./lamp.mjs";
import {store} from "./mall.mjs";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";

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

test("the embedded page clears the native link before loading game funds",()=>{
    const script=readFileSync(new URL("lamp.js",import.meta.url),"utf8");
    const ticket="jid=14&key="+"x".repeat(30);
    for(const hash of ["#guide?"+ticket,"#lamp?"+ticket,"#guide","#game"]){
        const requests=[];
        const el={};
        const location={pathname:hash==="#game"?"/community/magic-lamp":"/genie",hash,search:""};
        const history={replaceState(a,b,url){location.hash=url.slice(url.indexOf("#"));}};
        class Xhr{
            headers={};
            open(method,url){assert.equal(url,"/community/lamp");this.method=method}
            setRequestHeader(k,v){this.headers[k]=v}
            send(body){requests.push([this,body]);}
        }
        runInNewContext(script,{window:{history},location,document:{getElementById(){return el}},XMLHttpRequest:Xhr});
        assert.equal(location.hash,"#game");
        if(!hash.includes("?")){
            assert.equal(requests.length,0);
            continue;
        }
        const [open,body]=requests[0];
        assert.equal(open.method,"POST");
        assert.equal(JSON.parse(body).ticket,ticket);
        assert.equal(open.headers["X-Rusty-Window"],"open");
        open.responseText=JSON.stringify({slot:"b".repeat(32)});
        open.onload();
        assert.equal(requests[1][0].method,"GET");
        assert.equal(requests[1][0].headers["X-Rusty-Window"],"b".repeat(32));
    }
});

// Use the public page flow with fake receipts. No game session or purchases.
function wishPage({canvas=true,reduced=false,broken=false}={}){
    const script=readFileSync(new URL("lamp.js",import.meta.url),"utf8");
    const requests=[],frames=new Map(),elements={},children={};
    let now=100,painted=0,card=null;
    class Xhr{
        open(method,url){assert.equal(url,"/community/lamp");this.method=method}
        setRequestHeader(){}
        send(body){this.order=body && JSON.parse(body);requests.push(this)}
        reply(result,status=200){this.status=status;this.responseText=JSON.stringify(result);this.onload()}
    }
    const context=new Proxy({clearRect(){painted++},createRadialGradient(){
        if(broken)throw Error("Canvas disabled");
        return {addColorStop(){}};
    },createLinearGradient(){return {addColorStop(){}}}},{get:(obj,key)=>obj[key]||(()=>{})});
    const parentNode={insertBefore(node){card=node},removeChild(){card=null}};
    const document={
        getElementById(id){return elements[id]??={parentNode}},
        createElement(){return {parentNode,getElementsByTagName(tag){
            return [children[tag]??={style:{},getContext:()=>canvas?context:null}];
        }}}
    };
    const window={confirm:()=>true,matchMedia:()=>({matches:reduced}),
        setTimeout(fn){frames.set(1,fn);return 1},clearTimeout(id){frames.delete(id)}};
    runInNewContext(script,{window,document,location:{pathname:"/genie",hash:"",search:""},
        XMLHttpRequest:Xhr,Date:class extends Date{constructor(){super(now)}}});
    const state={rooms:[{room:"Weapon",title:"Coupon",chance:1}],common:[],server:1,
        history:[],username:"Test",cleaners:2,premium:10,request:"test"};
    requests[0].reply(state);
    return {requests,elements,children,frames,state,card:()=>card,painted:()=>painted,
        tick(ms){now+=ms;frames.get(1)()}};
}

test("one confirmed draw, one reveal, no extra spend on refresh, double click or skip",()=>{
    for(const skip of [false,true]){
        const p=wishPage();
        p.elements.draw.onclick();
        p.elements.draw.onclick();
        assert.equal(p.card(),null);
        assert.equal(p.requests.length,2);
        assert.equal(p.requests[1].order.op,"draw");
        p.requests[1].reply({prize:"Coupon <rare>"});
        p.requests[2].reply({...p.state,cleaners:1});
        p.elements.draw.onclick();
        assert.equal(p.requests.length,3);
        p.tick(600);
        assert.equal(p.painted(),2);
        assert.equal(p.children.strong.textContent,"Calling the Genie…");
        assert.doesNotMatch(p.elements.message.textContent,/Coupon/);
        if(skip)p.children.button.onclick();
        else p.tick(800);
        assert.equal(p.children.strong.textContent,"Coupon <rare>");
        assert.match(p.elements.message.textContent,/Coupon <rare>/);
        assert.equal(p.frames.size,0);
        assert.equal(p.requests.filter(r=>r.method==="POST").length,1);
        p.elements.room0.onclick.call({id:"room0"});
        assert.equal(p.card(),null);
    }
});

test("reduced motion, unavailable or failing canvas show the receipt immediately even if refresh fails",()=>{
    for(const options of [{reduced:true},{canvas:false},{broken:true}]){
        const p=wishPage(options);
        p.elements.draw.onclick();
        p.requests[1].reply({prize:"HP potion"});
        p.requests[2].onerror();
        assert.equal(p.frames.size,0);
        assert.equal(p.children.strong.textContent,"HP potion");
        assert.match(p.elements.message.textContent,/Reward delivered/);
        assert.equal(p.requests.length,3);
    }
});

test("declines, connection errors and Cleaner purchases never show a winning animation",()=>{
    for(const op of ["decline","disconnect","buy"]){
        const p=wishPage();
        p.elements[op==="buy"?"buy":"draw"].onclick();
        if(op==="disconnect")p.requests[1].ontimeout();
        else if(op==="decline")p.requests[1].reply({error:"Chest full"},409);
        else p.requests[1].reply({prize:null});
        assert.equal(p.card(),null);
        assert.equal(p.frames.size,0);
    }
});

const url=process.env.LAMP_TEST_OWNER;
test("native Lamp spends only against the live character ticket",{skip:!url},async t=>{
    assert.equal(new URL(url).hostname,"127.0.0.1");
    assert.match(new URL(url).pathname,/^\/qa_lamp/);
    const db=new pg.Client({connectionString:url});
    await db.connect();
    t.after(async()=>{await db.query("ROLLBACK");await db.end()});
    await db.query("BEGIN");
    await db.query("INSERT INTO servers(id,name,address,token,rpc_address) VALUES(1,'QA','127.0.0.1','disabled','127.0.0.1') ON CONFLICT (id) DO NOTHING");
    const name="qa"+randomUUID().slice(0,8);
    const {rows:[who]}=await db.query("INSERT INTO users(username,password) VALUES($1,'disabled') RETURNING id",[name]);
    await db.query("INSERT INTO road_accounts(user_id,email) VALUES($1,$2)",[who.id,name+"@example.invalid"]);
    await db.query("INSERT INTO silk_wallet(user_id,premium) VALUES($1,10)",[who.id]);
    const {rows:[actor]}=await db.query("INSERT INTO characters(user_id,server_id,charname,character_type,scale) VALUES($1,1,$2,1907,68) RETURNING id",[who.id,name]);
    const key=randomUUID().replaceAll("-","").slice(0,30);
    const {rows:[ticket]}=await db.query("INSERT INTO user_item_mall(user_id,character_id,server_id,key,expiry) VALUES($1,$2,1,$3,now()+interval '15 seconds') RETURNING id",[who.id,actor.id,"https:"+key]);
    await db.query("SET LOCAL ROLE rusty_website");
    const lamp=magicLamp(db,1),mall=store(db,1),req={headers:{}};
    const slot=await lamp.open(mall,new URLSearchParams({jid:ticket.id,key}),{setHeader(k,v){req.headers.cookie=v.split(";")[0]}});
    const u=await lamp.current(mall,req,slot);
    assert.equal(u.username,name);
    const buy={op:"buy",request:(await lamp.view(u)).request};
    lamp.consume(u,buy);
    await lamp.order(u,buy);
    const state=await lamp.view(u);
    assert.deepEqual([state.premium,state.cleaners],[0,1]);
    await db.query("RESET ROLE");
    await db.query("DELETE FROM user_item_mall WHERE id=$1",[ticket.id]);
    await db.query("SET LOCAL ROLE rusty_website");
    await assert.rejects(lamp.current(mall,req,slot),{status:403});
    await assert.rejects(lamp.order(u,{op:"draw",room:"Weapon",request:state.request}),{status:403});
    assert.equal((await lamp.view(u)).cleaners,1);
});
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
