import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

// Use an isolated settings directory and never submit a real notice to a shard.
test("local dashboard separates status, admin controls and cross-origin requests", { timeout: 15000 }, async t => {
    const probe = createServer().listen(0, "127.0.0.1");
    await once(probe, "listening");
    const { port } = probe.address();
    const base = "http://127.0.0.1:" + port;
    probe.close();
    await once(probe, "close");
    const dir = mkdtempSync(join(tmpdir(), "smc-local-"));
    const script = fileURLToPath(new URL("server.mjs", import.meta.url));
    const child = spawn(process.execPath, [script, "--local", "--port", String(port)], {
        env: { ...process.env, LOCALAPPDATA: dir }, windowsHide: true,
    });
    const done = once(child, "exit");
    t.after(async () => {
        if (child.exitCode === null) child.kill();
        await done;
        rmSync(dir, { recursive: true, force: true });
    });
    const output = await Promise.race([once(child.stdout, "data"), done.then(() => null)]);
    assert.match(String(output?.[0]), /SMC ready/);
    assert.equal(existsSync(join(dir, "SilkyRoad", "SMC", "session.key")), false);
    const home = await fetch(base);
    assert.equal(home.status, 200);
    const html = await home.text();
    assert.match(html, /Server notices/);
    assert.match(html, /Scheduled restarts/);
    assert.doesNotMatch(html, /Open-Silkroad-Admin/);
    assert.equal((await fetch(base + "/api/config")).status, 401);
    assert.equal((await fetch(base + "/api/notice", { method: "POST", body: "{}" })).status, 401);
    const session = headers => fetch(base + "/api/local-session", { method: "POST", headers });
    const browser = { Origin: base, "Sec-Fetch-Site": "same-origin", "X-Silkroad-Console": "local" };
    for (const patch of [
        { Origin: "" }, { Origin: "null" }, { Origin: "http://localhost:" + port },
        { "Sec-Fetch-Site": "cross-site" }, { "Sec-Fetch-Site": "same-site" },
        { "X-Silkroad-Console": "" }, { "X-Forwarded-For": "192.0.2.1" },
        { Forwarded: "for=192.0.2.1" },
    ]) {
        assert.equal((await session({ ...browser, ...patch })).status, 403);
    }
    assert.equal((await session({})).status, 403);
    assert.equal((await fetch(base + "/api/local-session")).status, 401);
    const issued = await session(browser);
    assert.equal(issued.status, 200);
    assert.equal(issued.headers.get("cache-control"), "no-store");
    const { key } = await issued.json();
    assert.match(key, /^[a-f0-9]{64}$/);
    assert.equal(String(output[0]).includes(key) || html.includes(key), false);
    const headers = { Authorization: "Bearer " + key, Origin: base, "Content-Type": "application/json" };
    const savePlan = (h, data) => fetch(base + "/api/schedule", {
        method: "PUT", headers: h, body: JSON.stringify(data),
    });
    assert.equal((await savePlan({}, {})).status, 401);
    assert.equal((await savePlan({ ...headers, Origin: "https://elsewhere.invalid" }, {})).status, 403);
    assert.equal((await (await fetch(base + "/api/overview")).json()).schedule, undefined);
    const { schedule } = await (await fetch(base + "/api/overview", { headers })).json();
    assert.equal(schedule.enabled, false);
    const plan = { enabled: false, time: "04:30", days: [1,3], revision: schedule.revision };
    assert.equal((await savePlan(headers, { ...plan, time: "25:00" })).status, 400);
    assert.equal((await savePlan(headers, plan)).status, 200);
    assert.equal((await savePlan(headers, plan)).status, 409);
    const savedPlan = (await (await fetch(base + "/api/overview", { headers })).json()).schedule;
    assert.equal(savedPlan.time, "04:30");
    assert.deepEqual(savedPlan.days, [1,3]);
    for (const name of ["players", "items", "change", "restart"]) {
        const url = base + "/api/" + name;
        assert.equal((await fetch(url, { method: "POST", body: "{}" })).status, 401);
        assert.equal((await fetch(url, { method: "POST", headers: { ...headers, Origin: "https://elsewhere.invalid" }, body: "{}" })).status, 403);
    }
    assert.equal((await fetch(base + "/api/restart", {method:"POST", headers, body:"{}"})).status, 409);
    assert.equal((await fetch(base + "/api/notice", {
        method: "POST", headers: { ...headers, Origin: "https://example.invalid" }, body: "{}",
    })).status, 403);
    assert.equal((await fetch(base + "/api/notice", { method: "POST", headers, body: "{}" })).status, 400);
    const { settings } = await (await fetch(base + "/api/config", { headers })).json();
    const update = { revision: settings.revision, overrides: { "game.loot.rate": 2 }, zones: [] };
    const save = () => fetch(base + "/api/settings", { method: "PUT", headers, body: JSON.stringify(update) });
    assert.equal((await save()).status, 200);
    assert.equal((await save()).status, 409);
    const stored = JSON.parse(readFileSync(join(dir, "SilkyRoad", "SMC", "smc-settings.json"), "utf8"));
    assert.equal(stored.smc.overrides["game.loot.rate"], 2);
});
