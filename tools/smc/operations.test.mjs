import assert from "node:assert/strict";
import {test} from "node:test";
import {mkdtempSync,rmSync,writeFileSync} from "node:fs";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {validate,defaults,pvpManager} from "./pvp.mjs";
import {rates,loginReady} from "./health.mjs";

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
