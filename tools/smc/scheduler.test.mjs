import { strict as assert } from "node:assert";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { scheduler, nextStart } from "./scheduler.mjs";
import { localAgent } from "./local-agent.mjs";
import { advertisedAgent, localPair, restartPair } from "./world-restart.mjs";

const minute = 60000;
const due = +new Date(2026, 10, 9, 4);
const config = { enabled: true, days: [1, 3], time: "04:00" };

function fixture(t, options = {}) {
    const dir = mkdtempSync(join(tmpdir(), "smc-clock-"));
    t.after(() => rmSync(dir, { recursive: true, force: true }));
    const file = join(dir, "schedule.json");
    let date = due - 16 * minute;
    const messages = [], runs = [];
    const open = () => scheduler({
        file, audit() {}, now: () => date,
        notice: async ({ message }) => { messages.push(message); return [200, { nodes: 2 }]; },
        restart: async at => { runs.push(at); return "success"; }, ...options,
    });
    const schedule = open();
    assert.equal(schedule.view().enabled, false);
    schedule.save({ ...config, revision: schedule.view().revision });
    return { schedule, open, file, messages, runs, advance: value => date = due + value };
}

test("uses server calendar days and always leaves a full minute of warning", () => {
    assert.equal(nextStart(config, due - minute), due);
    assert.equal(nextStart(config, due - minute + 1), +new Date(2026, 10, 11, 4));
    assert.equal(nextStart({ ...config, enabled: false }, due), null);
    assert.equal(nextStart({ ...config, days: [1], time: "00:00" }, due), +new Date(2026, 10, 16));
});

test("notices survive reloads without duplicates and the next run is durable before restart", async t => {
    const f = fixture(t);
    for (const lead of [15, 5, 1]) {
        f.advance(-lead * minute + 1200);
        await f.open().tick();
        await f.open().tick();
    }
    assert.deepEqual(f.messages.map(m => m.match(/in (\d+)/)[1]), ["15","5","1"]);
    f.advance(1000);
    const portal = f.open();
    await Promise.all([portal.tick(), portal.tick()]);
    await f.open().tick();
    assert.deepEqual(f.runs, [due]);
    assert.equal(f.open().view().last.status, "success");
    assert.equal(f.open().view().next, +new Date(2026, 10, 11, 4));
});

test("missed, rejected, partial and uncertain final notices prevent shutdown", async t => {
    for (const reply of [[502], [429], [200, { nodes: 1 }], null]) {
        const f = fixture(t, { notice: async () => reply });
        f.advance(-minute);
        await f.schedule.tick();
        f.advance(0);
        await f.schedule.tick();
        assert.equal(f.schedule.view().last.status, "unwarned");
        assert.deepEqual(f.runs, []);
    }
    const f = fixture(t);
    f.advance(-minute);
    await f.schedule.tick();
    f.advance(minute);
    await f.open().tick();
    assert.equal(f.open().view().last.status, "missed");
    assert.deepEqual(f.runs, []);
});

test("disabled, corrupt and invalid plans fail closed", async t => {
    const f = fixture(t);
    const revision = f.schedule.view().revision;
    for (const patch of [{ days: [] }, { days: [1,1] }, { days: [7] }, { time: "4:00" }, { enabled: 1 }]) {
        assert.throws(() => f.schedule.save({ revision, ...config, ...patch }));
    }
    f.advance(-minute);
    await f.schedule.tick();
    assert.equal(f.schedule.save({ ...config, revision, enabled: false })[0], 200);
    f.advance(0);
    await f.open().tick();
    assert.deepEqual(f.runs, []);
    writeFileSync(f.file, "{");
    assert.ok(f.open().view().fault);
    assert.equal(f.open().view().enabled, false);
});

test("an interrupted restart is not repeated and edits are blocked while running", async t => {
    let finish;
    const f = fixture(t, { restart: () => new Promise(resolve => finish = resolve) });
    f.advance(-minute);
    await f.schedule.tick();
    f.advance(0);
    const task = f.schedule.tick();
    assert.equal(f.schedule.save({})[0], 409);
    assert.equal(f.open().view().last.status, "unconfirmed");
    assert.ok(f.open().view().next > due);
    finish("blocked");
    await task;
    assert.equal(f.schedule.view().last.status, "blocked");
});

test("only an internal schedule can start while occupied and it excludes other controls", async () => {
    const agent = localAgent("test", async () => ({
        checked: Date.now(), agent: true, database: true, gateway: true, pids: { agent: 23 },
        rpc: { healthy: true, accepting: true, sessions: 2, reservations: 1 },
    }), () => {});
    assert.equal((await agent.call("restart", { revision: "x", scheduled: true }, "x"))[0], 409);
    assert.equal((await agent.call("scheduledRestart", {}))[0], 404);
    await agent.scheduledRestart(async pid => {
        assert.equal(pid, 23);
        assert.equal((await agent.call("change", {}))[0], 409);
        assert.equal((await agent.call("restart", {}))[0], 409);
        assert.equal(await agent.scheduledRestart(() => assert.fail()), "busy");
    });
    assert.equal(agent.restarting, false);
});

const nodes = [
    { node_kind: "Agent", service_addr: "127.0.0.1:15780" },
    { node_kind: "GameServer", service_addr: "127.0.0.1:16001" },
];
test("shutdown requires the exact local agent and world pair", () => {
    assert.ok(localPair(nodes));
    assert.ok(!localPair([...nodes, { node_kind: "Gateway" }]));
    assert.ok(!localPair([nodes[0], { ...nodes[1], service_addr: "other:16001" }]));
    assert.ok(!localPair([nodes[0]]));
});

test("an agent can advertise only the configured address behind a local listener", () => {
    const config = 'listen-address = "127.0.0.1"\r\nlisten-port = 15780\r\nexternal-address = "192.0.2.17:15780"\r\n[game]';
    const published = [{ ...nodes[0], service_addr: "192.0.2.17:15780" }, nodes[1]];
    assert.ok(localPair(published, advertisedAgent(config)));
    assert.ok(localPair(nodes, advertisedAgent(config)));
    for (const bad of [config.replace("127.0.0.1","0.0.0.0"), config.replace(".17:",".18:"),
        config.replace(":15780",":8888"), "[other]\n" + config, ""]) {
        assert.ok(!localPair(published, advertisedAgent(bad)));
    }
});

test("lost shutdown response still restores world before agent, checks health and never retries shutdown", async () => {
    const pids = { agent: 11, gameserver: 12, shard: 13 };
    const actions = [];
    const map = new Map([["127.0.0.1:15900",13]]);
    const context = {
        pids, ports: async () => map, wait: async fn => fn(), alive: () => false,
        health: async () => ({ healthy: true, accepting: true }),
        call: async path => {
            actions.push(path);
            if (path === "shutdown") throw new Error("lost reply");
            return { nodes };
        },
        launch: async name => {
            actions.push(name);
            if (name === "gameserver") { map.set("127.0.0.1:16001", 21); return 21; }
            map.set("127.0.0.1:15780",22);
            map.set("127.0.0.1:15337",22);
            return 22;
        },
    };
    assert.equal(await restartPair(context), "success");
    assert.deepEqual(actions, ["shutdown","gameserver","agent","cluster/status"]);
    actions.length = 0;
    assert.equal(await restartPair(context), "unconfirmed");
    assert.deepEqual(actions, ["shutdown"]);
});
