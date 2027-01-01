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
    assert.equal(view.winter.snowflakeGoal,0);
    view.winter.snowflakeGoal=500;
    Object.assign(view.events.winter,{enabled:true,start:100,end:200});
    assert.equal(store.save(view,50)[0],200);
    assert.equal(store.save(view,50)[0],409);
    const changed=await store.view();
    assert.equal(changed.events.winter.start,100);
    assert.equal(changed.winter.snowflakeGoal,500);
    assert.equal(changed.report.active.length,0);
    changed.events.winter.start=180;
    assert.equal(store.save(changed,150)[0],400);
    changed.events.winter.start=100;
    changed.events.winter.enabled=false;
    assert.equal(store.save(changed,150)[0],200);
});
test("the shared Snowflake goal can be edited during a live round without rescheduling",async t=>{
    const store=fixture(t,{active:["winter"],flakes:150,goal:21000});
    let view=await store.view();
    Object.assign(view.events.winter,{enabled:true,start:100,end:200});
    assert.equal(store.save(view,50)[0],200);
    for(const snowflakeGoal of [500,0]){
        view=await store.view();
        view.winter.snowflakeGoal=snowflakeGoal;
        assert.equal(store.save(view,150)[0],200);
        const saved=await store.view();
        assert.equal(saved.winter.snowflakeGoal,snowflakeGoal);
        assert.deepEqual(saved.events.winter,view.events.winter);
    }
});
test("Invalid times, percentages, words, tiers and reward injections are rejected",()=>{
    for(const change of [
      p=>p.events.winter.enabled=true,p=>p.events.lucky.chance=0,p=>p.events.letters.chance=101,
      p=>p.events.lucky.weights[40000]=5,p=>p.word="HAPPY",p=>p.winter.percent=50,p=>p.winter.minutes=1,p=>p.winter.level=125,p=>p.boxes=-2,
      p=>Object.keys(p.events.winter.weights).forEach(k=>p.events.winter.weights[k]=0)
    ]){const p=structuredClone(defaults);change(p);assert.throws(()=>validate(p));}
    assert.equal(validate(defaults).word,"THANKS");
    const legacy=structuredClone(defaults);
    delete legacy.winter.snowflakeGoal;
    assert.equal(validate(legacy).winter.snowflakeGoal,0);
    for(const goal of [-10,15,10.5,"100",null,2147483650]){
        legacy.winter.snowflakeGoal=goal;
        assert.throws(()=>validate(legacy));
    }
});
test("Public event cards respect disabled events and show the active gauge",()=>{
    const js=readFileSync(new URL("./community/world-ui.js",import.meta.url),"utf8");
    const render=runInNewContext(js.slice(js.indexOf("function seasonalEvents("),js.indexOf("\n}",js.indexOf("function seasonalEvents("))+2)+";seasonalEvents",
       {e:String,num:String,pct:String,clock:String,stamp:String,locale:"en"});
    assert.equal(render({},0),"");
    assert.equal(render({seasonal:{events:[]}},0),"");
    const cards=render({seasonal:{events:[{key:"winter",active:true,name:"Freezing Winter",start:50,end:220}],goalPerCharacter:1000,goal:3000,flakes:30,level:140,until:200}},100);
    assert.match(cards,/Freezing Winter/);
    assert.match(cards,/1000 Snowflakes per character/);
    assert.match(cards,/30 \/ 3000/);
    const manual=render({seasonal:{events:[{key:"winter",active:true,name:"Freezing Winter",start:50,end:220}],snowflakeGoal:500,goal:500,flakes:150}},100);
    assert.match(manual,/500 Snowflakes for the whole server/);
    assert.doesNotMatch(manual,/per character/);
    const upcoming=render({seasonal:{events:[{key:"winter",active:false,name:"Freezing Winter",start:150,end:220}],goalPerCharacter:1234}},100);
    assert.match(upcoming,/1234 Snowflakes per character/);
    assert.doesNotMatch(upcoming,/<progress/);
    assert.doesNotMatch(cards,/Lucky Box/);
});

test("Balloon Carnival preserves a single midnight cutoff and the other event settings",async t=>{
    const store=fixture(t,{active:["carnival"]});
    const draft=await store.view();
    assert.equal(draft.carnival,null);
    const today=Date.parse("2026-12-27T00:00:00-06:00"),midnight=Date.parse("2026-12-28T00:00:00-06:00");
    draft.carnival={enabled:true,start:today,end:midnight};
    assert.equal(store.save(draft,today)[0],200);
    const view=await store.view();
    assert.deepEqual(view.carnival,draft.carnival);
    assert.deepEqual(view.events,draft.events);
    assert.deepEqual(view.report.active,["carnival"]);
    assert.equal(store.save({...view,carnival:null},today)[0],400);
    assert.equal(store.save({...view,carnival:{...view.carnival,start:today+1000}},today)[0],400);
    assert.equal(store.save(view,midnight)[0],200);
    const ended=await store.view();
    ended.carnival.enabled=false;
    assert.equal(store.save(ended,midnight)[0],200);
    assert.equal((await store.view()).carnival.enabled,false);
});
test("Carnival rejects invalid dates, expired activations and forged controls",async t=>{
    const store=fixture(t),draft=await store.view();
    for(const carnival of [{enabled:1,start:1,end:100},{enabled:true,start:0,end:0},
      {enabled:true,start:1,end:1},{enabled:true,start:1,end:50},{enabled:true,start:1,end:4102444800001}]){
        assert.equal(store.save({...draft,carnival},50)[0],400);
    }
    assert.equal(store.save({...draft,carnival:{enabled:true,start:1,end:100,prizes:[123]}},50)[0],200);
    assert.deepEqual((await store.view()).carnival,{enabled:true,start:1,end:100});
});

test("Chicago scheduling handles both DST transitions, independent of browser zone",()=>{
    const js=readFileSync(new URL("./ui/local.js",import.meta.url),"utf8");
    const {serverInstant,localTime}=runInNewContext(js.slice(js.indexOf('const zone="America/Chicago"'),js.indexOf("function progress(data)"))+";({serverInstant,localTime})");
    assert.equal(localTime(Date.parse("2026-12-28T06:00Z")),"2026-12-28T00:00");
    assert.equal(serverInstant("2026-12-28T00:00"),Date.parse("2026-12-28T06:00Z"));
    assert.equal(serverInstant("2027-07-04T00:00"),Date.parse("2027-07-04T05:00Z"));
    assert.ok(Number.isNaN(serverInstant("2027-03-14T02:30")));
    assert.equal(serverInstant("2027-11-07T01:30"),Date.parse("2027-11-07T06:30Z"));
});
