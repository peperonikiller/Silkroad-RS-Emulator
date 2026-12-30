import test from "node:test";
import {localControl,request} from "./swarm-ipc.mjs";
import {once} from "node:events";
import assert from "node:assert/strict";
import { EventEmitter } from "node:events";
import { PassThrough } from "node:stream";
import { mkdtempSync,rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { swarmManager } from "./swarm.mjs";

test("Swarm requires validated saved settings, confirmation and exclusive ownership",t=>{
    const dir=mkdtempSync(join(tmpdir(),"swarm-"));
    t.after(()=>rmSync(dir,{recursive:true,force:true}));
    const child=Object.assign(new EventEmitter(),{stdin:new PassThrough(),stdout:new PassThrough()});
    let calls=0;
    const open=()=>swarmManager(dir,dir,process.execPath,()=>{},(exe,args,opts)=>{
        calls++;
        assert.equal(exe,process.execPath);
        assert.equal(opts.cwd,dir);
        assert.deepEqual(args,["siege","4","60","1","2000"]);
        return child;
    });
    const m=open();
    const settings={...m.view().settings,enabled:true,scenario:"siege"};
    const save={action:"save",revision:0,settings};
    assert.equal(m.change({action:"start",revision:0,confirm:"crowd"})[0],409);
    for(const bad of [{scenario:"shell"},{rate:9},{players:1},{players:66},{seconds:0},{interval:1},{enabled:1}])
        assert.equal(m.change({...save,settings:{...settings,...bad}})[0],400);
    assert.equal(m.change(save)[0],200);
    assert.equal(m.change(save)[0],409);
    assert.equal(open().view().active,false);
    assert.deepEqual(open().view().settings,settings);
    const start={action:"start",revision:1,confirm:"siege"};
    assert.equal(m.change({...start,confirm:"crowd"})[0],400);
    assert.equal(m.change(start)[0],200);
    assert.equal(m.change(start)[0],409);
    assert.equal(calls,1);
    child.stdout.write('{"stage":"running","joined":4,"secret":25}\n');
    assert.equal(m.view().run.joined,4);
    assert.equal(m.view().run.secret,undefined);
    assert.equal(m.change({...save,revision:1,settings:{...settings,enabled:false}})[0],200);
    assert.equal(child.stdin.writableEnded,true);
    child.emit("close",0);
    assert.equal(m.view().run.stage,"stopped");
    assert.equal(open().view().settings.enabled,false);
});

test("local MCP obeys the admin switch, revision, session reserve and order limits",async t=>{
    const dir=mkdtempSync(join(tmpdir(),"swarm-control-"));
    const child=Object.assign(new EventEmitter(),{stdin:new PassThrough(),stdout:new PassThrough()});
    const m=swarmManager(dir,dir,process.execPath,()=>{},()=>child);
    const ipc=localControl(dir,m,()=>{});
    t.after(()=>{ipc.close();rmSync(dir,{recursive:true,force:true});});
    await once(ipc,"listening");
    const call=(name,args={})=>request(dir,"swarm_"+name,args).catch(e=>{throw Error(name+" "+JSON.stringify(args)+" "+e.message)});
    assert.equal((await call("status")).data.active,false);
    const settings={...m.view().settings,enabled:true,scenario:"population",players:975,rate:8,seconds:180};
    const save={action:"save",revision:0,settings};
    assert.equal(m.change({...save,settings:{...settings,players:976}})[0],400);
    assert.equal(m.change(save)[0],200);
    assert.equal((await call("start",{revision:1,confirm:"population"})).status,409);
    assert.equal(m.change({...save,revision:1,settings:{...settings,mcp:true}})[0],200);
    assert.equal((await call("start",{revision:1,confirm:"population"})).status,409);
    assert.equal((await call("start",{revision:2,confirm:"population"})).status,200);
    child.stdout.write('{"stage":"running","joined":100,"peak":100,"p95":101}\n');
    assert.equal((await call("status")).data.run.peak,100);
    for(const order of [{order:"patrol",first:1,last:65},{order:"focus",first:1,last:2,target:4},{order:"leave",first:-1,last:2},{order:"raw"}])
        assert.equal((await call("order",order)).status,400);
    for(const order of [{order:"pause"},{order:"resume"},{order:"patrol",first:1,last:5}]){
        assert.equal((await call("order",order)).status,200);
        assert.deepEqual(JSON.parse(child.stdin.read().toString()),order);
    }
    assert.equal((await call("stop")).status,200);
    child.emit("close",0);
    assert.equal(m.view().run.stage,"stopped");
});
