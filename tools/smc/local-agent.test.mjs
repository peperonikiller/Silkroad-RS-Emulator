import test from "node:test";
import assert from "node:assert/strict";
import { localAgent } from "./local-agent.mjs";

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
