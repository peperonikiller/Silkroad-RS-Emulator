import assert from "node:assert/strict";
import {test} from "node:test";
import {mkdtempSync,rmSync,writeFileSync,readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {validate,defaults,pvpManager} from "./pvp.mjs";
import {rates,loginReady} from "./health.mjs";

test("admin navigation shows one page and only requests metrics on the relevant pages",async()=>{
    const read=name=>readFileSync(new URL("./ui/"+name,import.meta.url),"utf8");
    const html=read("local.html");
    const ids=[...html.matchAll(/\bid="([^"]+)"/g)].map(m=>m[1]);
    assert.equal(ids.length,new Set(ids).size);
    const pages=ids.filter(id=>id.endsWith("Page"));
    const element=()=>({classList:{toggle(){}},setAttribute(){},removeAttribute(){},addEventListener(){},querySelectorAll(){return []}});
    const nodes=Object.fromEntries(ids.map(id=>[id,element()]));
    const nav=html.split('<nav id="communityTools"')[1].split("</nav>")[0];
    const links=[...html.replace(nav,"").matchAll(/<a href="(#[a-z]+)"><svg/g)].map(m=>({...element(),hash:m[1]}));
    const tools=[...nav.matchAll(/<a (?:id="(\w+)" hidden )?href="(#[^"]+)">/g)].map(([,id,hash])=>
        Object.assign(id?nodes[id]:element(),{hash}));
    assert.deepEqual(tools.map(a=>a.hash),["#history","#silk","#drops","#supporters","#downloads","#notices","#new/news","#forum/staff"]);
    nodes.communityTools.querySelectorAll=()=>tools;
    nodes.discordAdmin.hash="#discord";
    nodes.mailSettings.hash="#sender";
    nodes.communityPage.shadowRoot={};
    const changes=[];
    nodes.communityPage.dispatchEvent=()=>changes.push(location.hash);
    const events={},location={hash:"#overview"},calls=[];
    nodes.findTool.value="";
    runInNewContext(read("operations.js"),{
        admin:true,location,Event,$:id=>nodes[id],setInterval(){},MutationObserver:class{observe(){}},
        addEventListener(name,fn){events[name]=fn},
        document:{addEventListener(){},querySelectorAll:s=>s.startsWith(".opsLinks a")?links:[]},
        window:{scrollTo(){},loadSwarm(){calls.push("swarm")},loadParity(){calls.push("parity")}},
        api:path=>{calls.push(path);return Promise.reject(Error("offline"))},text(){}
    });
    for(const key of ["seasons","players","consignment","settings","overview","other","parity","swarm","health","pvp"]){
        location.hash="#"+key;
        events.hashchange();
        await new Promise(resolve=>setImmediate(resolve));
        const shown=key==="consignment"?"settings":key==="other"?"overview":key;
        assert.deepEqual(pages.filter(id=>!nodes[id].hidden),[shown+"Page"]);
    }
    for(const [path,key,expected] of [
        ["/operator","discord","overview"],["/admin","discord","community"],["/admin","discord/rewards","community"],
        ["/operator","silk","overview"],["/admin","silk","community"],["/admin","supporters","community"],
        ["/operator","downloads","overview"],["/admin","downloads","community"],
        ["/admin","history/gm/2","community"],["/admin","notices/4","community"],["/admin","new/news","community"],
        ["/admin","forum/staff","community"],["/admin","topic/14","community"],["/admin","moderation/archive","community"],
        ["/admin","sender","overview"],["/admin","mall","overview"],["/admin","players","players"]
    ]){
        Object.assign(location,{pathname:path,protocol:"https:",hash:"#"+key});
        events.hashchange();
        assert.deepEqual(pages.filter(id=>!nodes[id].hidden),[expected+"Page"]);
        assert.equal(changes.at(-1),location.hash);
    }
    assert.deepEqual(calls,["parity","swarm","server-health","pvp"]);
});

test("community views recheck access and ignore stale results after navigation",async()=>{
    const location={hash:"#silk"},publisher={},requests=[];
    const main={addEventListener(){},replaceChildren(){this.innerHTML=""},querySelectorAll:()=>[]};
    const root={addEventListener(){},getElementById:id=>id==="main"?main:null};
    let render,user=null,finish;
    const shell={attachShadow:()=>root,addEventListener(type,fn){if(type==="community-route")render=fn}};
    runInNewContext(readFileSync(new URL("./community/site.js",import.meta.url),"utf8"),{
        document:{getElementById:id=>id==="communityPage"?shell:publisher},
        addEventListener(){},window:{scrollTo(){}},location,AbortSignal,
        fetch:async path=>{
            requests.push(path);
            return {ok:true,json:async()=>{
                if(path==="/community/me")return {user};
                if(path.startsWith("/community/history?"))return new Promise(resolve=>finish=resolve);
                throw Error("Unexpected request");
            }};
        }
    });
    await render();
    assert.match(main.innerHTML,/Administrator sign-in required/);
    user={admin:true,publisher:false};
    location.hash="#new/news";
    await render();
    assert.equal(publisher.hidden,true);
    assert.match(main.innerHTML,/News publishing permission required/);
    assert.deepEqual(requests,["/community/me","/community/me"]);
    location.hash="#history/gm/2";
    const pending=render();
    await new Promise(resolve=>setImmediate(resolve));
    assert.equal(requests.at(-1),"/community/history?large=0&gm=1&page=2");
    shell.hidden=true;
    await render();
    finish({entries:[],more:false});
    await pending;
    assert.equal(main.innerHTML,"");
});

test("PvP defaults inherit all desks, reject invalid capacity and unsafe starts",()=>{
    const plan=defaults();
    assert.deepEqual(validate(plan),plan.events);
    for(const [i,patch] of [[0,{min:0}],[4,{max:101}],[4,{level:69}],[5,{max:9}],
        [1,{max:4,group:5}],[6,{min:1}],[7,{runs:2,start:1420,every:21}],[0,{days:0}]]){
        const p=defaults();
        Object.assign(p.events[i],patch);
        assert.throws(()=>validate(p));
    }
});
test("Shared desks reserve through the end of play across a week boundary",()=>{
    const p=defaults();
    Object.assign(p.events[0],{source:"custom",start:1430,days:64});
    Object.assign(p.events[1],{source:"custom",start:11,days:1});
    assert.throws(()=>validate(p),/Overlaps/);
    p.events[1].start=12;
    p.events[5].source="custom";
    validate(p);
    Object.assign(p.events[6],{source:"custom",runs:2,every:45});
    assert.throws(()=>validate(p),/Overlaps/);
});
test("A stale agent report is hidden and an invalid edit preserves the saved plan",t=>{
    const dir=mkdtempSync(join(tmpdir(),"smc-pvp-"));
    t.after(()=>rmSync(dir,{recursive:true,force:true}));
    const ctl=pvpManager(dir), plan=ctl.view();
    plan.events[4].source="custom";
    assert.equal(ctl.save(plan)[0],200);
    const current=ctl.view();
    assert.equal(current.events[4].source,"custom");
    assert.equal(ctl.save(plan)[0],409);
    current.events[4].min=111;
    assert.equal(ctl.save(current)[0],400);
    assert.equal(ctl.view().events[4].min,10);
    for(const age of [0,60000]){
        writeFileSync(join(dir,"pvp-status.json"),JSON.stringify({at:Date.now()-age,rows:Array(8).fill({})}));
        assert.equal(Boolean(ctl.view().report),age===0);
    }
});
test("Host rates exclude reset adapters, first samples and stale readings",()=>{
    const prev={at:1000,total:300,idle:50,adapters:{up:[10,40],reset:[100,100]}};
    const now={at:3000,total:500,idle:100,adapters:{up:[210,50],reset:[0,10]}};
    assert.deepEqual(rates(now,prev),{cpu:75,rx:100,tx:5});
    assert.equal(rates(now).cpu,null);
    assert.equal(rates({...now,at:50000},prev).rx,null);
    assert.equal(rates({...now,adapters:{}},prev).tx,null);
});

test("login readiness requires a fresh agent, world and matching shard services",()=>{
    const state={checked:123,agent:true,database:true,gateway:true,rpc:{healthy:true,accepting:true}};
    const ports=new Map([[15780,3],[15337,3],[15890,4],[15900,4],[16001,5]]);
    const owner=p=>ports.get(p);
    assert.equal(loginReady(state,owner,123),true);
    for(const p of ports.keys())assert.equal(loginReady(state,k=>k===p?null:owner(k),123),false);
    for(const p of [15337,15900])assert.equal(loginReady(state,k=>k===p?9:owner(k),123),false);
    assert.equal(loginReady(state,owner,30000),false);
    assert.equal(loginReady({...state,rpc:{healthy:true,accepting:false}},owner,123),false);
});
