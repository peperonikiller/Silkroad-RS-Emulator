import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { Readable } from "node:stream";
import { jsonBody } from "./request.mjs";
import { AGENT_BODY_LIMIT, localAgent } from "./local-agent.mjs";

function current(rpc = {}) {
    return { checked: Date.now(), database: true, agent: true, pids: { agent: 42 },
        rpc: { healthy: true, accepting: true, sessions: 0, reservations: 0, ...rpc } };
}
test("restart rejects sessions, logins, stale status and stale settings", async () => {
    for (const state of [null, current({sessions:1}),current({reservations:1}),current({sessions:null}),
        current({accepting:false}), {...current(), checked:0}, {...current(),database:false}]) {
        let calls=0;
        const admin=localAgent("key", async()=>state, ()=>{}, async()=>{calls++;return 44;});
        assert.equal((await admin.call("restart",{revision:"now"},"now"))[0],409);
        assert.equal(calls,0);
    }
    const admin=localAgent("key",async()=>current(),()=>{},async()=>44);
    assert.equal((await admin.call("restart",{revision:"old"},"now"))[0],409);
});

test("a manual restart can retire offline hunters but cannot disconnect anyone else", async () => {
    for (const [rpc, expected] of [
        [{ sessions: 2, offline_hunters: 2 }, 200],
        [{ sessions: 2, offline_hunters: 1 }, 409],
        [{ sessions: 1, offline_hunters: 1, reservations: 1 }, 409],
        [{ sessions: 1, offline_hunters: 2 }, 409],
        [{ sessions: 1, offline_hunters: "1" }, 409],
    ]) {
        let calls = 0;
        const admin = localAgent("key", async () => current(rpc), () => {}, async () => { calls++; return 43; });
        assert.equal((await admin.call("restart", { revision: "now" }, "now"))[0], expected);
        assert.equal(calls, expected === 200 ? 1 : 0);
    }
});

test("only one restart can run and it targets the observed agent", async () => {
    let resolve;
    const wait = new Promise(done=>{resolve=done;});
    const admin=localAgent("key",async()=>current(),()=>{},async pid=>{assert.equal(pid,42);await wait;return 43;});
    const restart=()=>admin.call("restart",{revision:"now"},"now");
    const job=restart();
    assert.equal(admin.restarting,true);
    assert.equal((await restart())[0],409);
    assert.equal((await admin.call("change",{}))[0],409);
    resolve();
    assert.equal((await job)[1].pid,43);
    assert.equal(admin.restarting,false);
});

test("only named agent operations are proxied, no user destination or headers", async () => {
    const admin=localAgent("private",async()=>current(),()=>{},async()=>43,async(url,opts)=>{
        assert.equal(url,"http://127.0.0.1:15337/smc/items");
        assert.equal(opts.headers.Authorization,"Bearer private");
        assert.equal(opts.redirect,"error");
        return Response.json([{name:"Sample"}]);
    });
    assert.equal((await admin.call("../request",{}))[0],404);
    assert.deepEqual(await admin.call("items",{term:"Sample"}),[200,[{name:"Sample"}]]);
});

test("portal management calls match the game router, request limit and authentication contract", async () => {
    const router=readFileSync(new URL("../../silkroad-agent/src/management/admin.rs",import.meta.url),"utf8");
    const routes=[...router.matchAll(/\.route\(\s*"\/smc\/([\w-]+)",\s*post\(/g)].map(m=>m[1]);
    assert.equal(Number(router.match(/DefaultBodyLimit::max\((\d+)\)/)?.[1]),AGENT_BODY_LIMIT);
    const actions=["players","holdings","radar","items","drops","change","crest","portraits","map-tile","world-report","bot-chat","bot-maps","bot-character"];
    assert.deepEqual(routes.sort(),[...actions,"restart"].sort());
    const sent=[];
    const admin=localAgent("fake",async()=>current(),()=>{},undefined,async(url,opts)=>{
        sent.push([url,opts.method,opts.headers.Authorization,opts.redirect]);
        return Response.json({});
    });
    for(const action of actions)assert.equal((await admin.call(action,{}))[0],200);
    assert.equal((await admin.call("players",{term:"字".repeat(700)}))[0],413);
    assert.deepEqual(sent,actions.map(a=>["http://127.0.0.1:15337/smc/"+a,"POST","Bearer fake","error"]));
});

test("pending chat deliveries delay restarts and never enter the admin change log",async()=>{
    const audits=[];
    let complete;
    const pending=new Promise(resolve=>{complete=resolve});
    const admin=localAgent("fake",async()=>({...current(),gateway:true}),(...a)=>audits.push(a),undefined,()=>pending);
    const delivery=admin.call("bot-chat",{send:{channel:"Global",text:"Test"}});
    assert.equal(await admin.scheduledRestart(()=>true),"busy");
    assert.equal((await admin.call("restart",{revision:"a"},"a"))[0],409);
    complete(Response.json({sequence:1}));
    assert.equal((await delivery)[0],200);
    assert.deepEqual(audits,[]);
    assert.equal(await admin.scheduledRestart(()=>true),true);
});

test("JSON readers count bytes and return client errors without echoing input",async()=>{
    function request(body,type="application/json; charset=utf-8"){
        const req=Readable.from([Buffer.from(body)]);
        req.headers={"content-type":type};
        return jsonBody(req,5);
    }
    assert.equal(await request('"字"'),"字");
    await assert.rejects(request('"字字"'),{status:413});
    await assert.rejects(request("yes"),{status:400,message:"Invalid JSON."});
    await assert.rejects(request(Buffer.from([34,255,34])),{status:400});
    await assert.rejects(request("{}","text/plain"),{status:415});
});
