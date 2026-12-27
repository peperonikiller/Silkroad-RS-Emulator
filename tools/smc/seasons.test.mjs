import test from "node:test";
import assert from "node:assert/strict";
import {mkdtempSync,rmSync,readFileSync} from "node:fs";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {runInNewContext} from "node:vm";
import {manager,defaults,validate} from "./seasons.mjs";

function fixture(t,report={}) {
    const folder=mkdtempSync(join(tmpdir(),"rr-schedule-"));
    t.after(()=>rmSync(folder,{recursive:true,force:true}));
    return manager(folder,{call:async name=>{
        assert.equal(name,"world-report");
        return [200,{sampled:Date.now(),seasonal:report}];
    }});
}
test("Schedules default off and two operators cannot overwrite a newer save", async t=>{
    const store=fixture(t,{active:[]});
    const view=await store.view();
    assert.deepEqual(view.report.active,[]);
    for(const row of Object.values(view.events)){
        assert.equal(row.enabled,false);
        for(const id of Object.keys(row.weights))assert.ok(view.names[id]);
    }
    Object.assign(view.events.winter,{enabled:true,start:100,end:200});
    assert.equal(store.save(view,50)[0],200);
    assert.equal(store.save(view,50)[0],409);
    const changed=await store.view();
    assert.equal(changed.events.winter.start,100);
    assert.equal(changed.report.active.length,0);
    changed.events.winter.start=180;
    assert.equal(store.save(changed,150)[0],400);
    changed.events.winter.start=100;
    changed.events.winter.enabled=false;
    assert.equal(store.save(changed,150)[0],200);
});
test("Invalid times, percentages, words, tiers and reward injections are rejected",()=>{
    for(const change of [
      p=>p.events.winter.enabled=true,p=>p.events.lucky.chance=0,p=>p.events.letters.chance=101,
      p=>p.events.lucky.weights[40000]=5,p=>p.word="HAPPY",p=>p.winter.percent=50,p=>p.winter.minutes=1,p=>p.winter.level=125,p=>p.boxes=-2,
      p=>Object.keys(p.events.winter.weights).forEach(k=>p.events.winter.weights[k]=0)
    ]){const p=structuredClone(defaults);change(p);assert.throws(()=>validate(p));}
    assert.equal(validate(defaults).word,"THANKS");
});
test("Public event cards respect disabled events and show the active gauge",()=>{
    const js=readFileSync(new URL("./community/world-ui.js",import.meta.url),"utf8");
    const render=runInNewContext(js.slice(js.indexOf("function seasonalEvents("),js.indexOf("\n}",js.indexOf("function seasonalEvents("))+2)+";seasonalEvents",
       {e:String,num:String,pct:String,clock:String,stamp:String,locale:"en"});
    assert.equal(render({},0),"");
    assert.equal(render({seasonal:{events:[]}},0),"");
    const cards=render({seasonal:{events:[{key:"winter",active:true,name:"Freezing Winter",start:50,end:220}],goal:110,flakes:30,level:140,until:200}},100);
    assert.match(cards,/Freezing Winter/);
    assert.match(cards,/30 \/ 110/);
    assert.doesNotMatch(cards,/Lucky Box/);
});
