import test from "node:test";
import assert from "node:assert/strict";
import {mkdtemp,rm} from "node:fs/promises";
import {join} from "node:path";
import {tmpdir} from "node:os";
import {economyMonitor} from "./economy.mjs";

test("gold samples preserve large integers, survive reload, ignore duplicates and flag only fresh changes",async t=>{
    const dir=await mkdtemp(join(tmpdir(),"rr-gold-"));
    t.after(()=>rm(dir,{recursive:true,force:true}));
    let calls=0,total="100000000000000000000",count=3;
    const pool={query:async(sql,args)=>{
        calls++;
        assert.match(sql,/deletion_end IS NULL/);
        assert.deepEqual(args,[9]);
        return {rows:[{total,count,private:"never retain"}]};
    }};
    const first=economyMonitor(pool,9,dir);
    const start=Date.UTC(2027,0,1);
    await first.sample(start);
    await first.sample(start+1);
    assert.equal(calls,1);
    const later=economyMonitor(pool,9,dir);
    total="105000000000000000000";
    await later.sample(start+3600000);
    const report=later.view(start+3600000);
    assert.equal(report.series.length,2);
    assert.equal(report.series[1].total,total);
    assert.equal(report.change,5);
    assert.equal(report.review,true);
    assert.equal(later.view(start+7200000).review,false);
    total="125000000000000000000";
    count++;
    await later.sample(start+7200000);
    assert.equal(later.view(start+7200000).review,false);
    await later.sample(start+9*86400000);
    assert.equal(later.view().series.length,1);
    assert.equal(JSON.stringify(later.view()).includes("private"),false);
});
