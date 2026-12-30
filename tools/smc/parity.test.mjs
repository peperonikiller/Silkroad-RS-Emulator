import {test} from "node:test";
import assert from "node:assert/strict";
import {mkdtempSync, rmSync, readFileSync, writeFileSync} from "node:fs";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {fields} from "./settings.mjs";
import {parityTracker} from "./parity.mjs";

function setup(t){
    const dir=mkdtempSync(join(tmpdir(),"parity-"));
    t.after(()=>rmSync(dir,{recursive:true,force:true}));
    const tracker=parityTracker(dir);
    const view=tracker.view();
    const body={...view.rows[0],version:view.version};
    return {dir,tracker,body,view};
}
test("scopes and baseline references are consistent",t=>{
    const {view}=setup(t);
    assert.equal(new Set(view.rows.map(r=>r.id)).size,view.rows.length);
    assert.equal(view.phases.length,6);
    for(const r of view.rows){
        assert(view.phases[r.phase-1] && view.statuses.includes(r.status));
        assert.equal(r.status==="Custom",r.scope==="Custom");
        assert(r.path && r.ref && r.next);
    }
    assert(view.rows.some(r=>r.scope==="Deferred"&&r.id==="mall"));
    const cap=fields.find(field=>field.key==="game.max-level").default;
    const defaults=readFileSync(new URL("../../silkroad-agent/conf/default.toml",import.meta.url),"utf8");
    assert.equal(cap,140);
    assert.match(defaults,/^max-level = 140$/m);
    assert.equal(view.milestone,"Level "+cap);
    for (const id of ["jupiter","arabia","sky","china-140","europe-140","higher-140"])
        assert.equal(view.rows.find(r=>r.id===id)?.scope,view.milestone);
    assert(view.rows.every(r=>[view.milestone,"Custom","Deferred"].includes(r.scope)));
});
test("only complete comparisons can be verified and stale edits cannot overwrite",t=>{
    const {dir,tracker,body}=setup(t);
    for(const change of [{id:"__proto__"},{status:"Done"},{status:"Custom"},{owner:123},{next:" "},
        {revision:"main"},{test:"x".repeat(801)},{pr:0},{status:"Tested"},{status:"Verified",evidence:"Seen",compared:true}]){
        assert.throws(()=>tracker.save({...body,...change}),{status:400});
    }
    const test={...body,status:"Tested",test:"Passed on test shard",revision:"abcdef0"};
    const v=tracker.save(test);
    assert.throws(()=>tracker.save(test),{status:409});
    const official={...test,version:v.version,status:"Verified",next:""};
    assert.throws(()=>tracker.save({...official,compared:true}),{status:400});
    assert.throws(()=>tracker.save({...official,evidence:"Live comparison"}),{status:400});
    const saved=tracker.save({...official,evidence:"Live comparison",compared:true,owner:"QA",pr:17});
    const restored=parityTracker(dir).view();
    assert.deepEqual(restored,saved);
    assert.equal(restored.rows[0].status,"Verified");
    assert.equal(restored.rows[0].original,body.status);
    assert.equal(restored.rows[0].owner,"QA");
    assert.equal(restored.rows[0].pr,17);
    assert.throws(()=>tracker.save({...body,version:restored.version,id:"bot",status:"Tested"}),{status:400});
});
test("unreadable state fails closed",t=>{
    const {tracker,dir,body}=setup(t);
    const file=join(dir,"parity-reviews.json");
    writeFileSync(file,"{");
    assert.throws(()=>tracker.save(body),{status:503});
    assert.equal(readFileSync(file,"utf8"),"{");
});
