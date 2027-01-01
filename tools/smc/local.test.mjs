import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { localAccess, setLogin } from "./auth.mjs";
import { randomBytes } from "node:crypto";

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
    const ids = [...html.matchAll(/ id="([^"]+)"/g)].map(m=>m[1]);
    assert.equal(new Set(ids).size,ids.length);
    assert.match(html, /Server notices/);
    assert.match(html, /Scheduled restarts/);
    assert.doesNotMatch(html, /Open-Silkroad-Admin/);
    assert.equal((await fetch(base + "/api/config")).status, 401);
    assert.equal((await fetch(base + "/api/notice", { method: "POST", body: "{}" })).status, 401);
    assert.match(html, /autocomplete="current-password"/);
    assert.match(html, /id="dashboard" hidden/);
    const password = randomBytes(20).toString("hex");
    const credentials = { username: "TestAdmin", password };
    const session = (headers, data = credentials) => fetch(base + "/api/local-session", {
        method: "POST", headers: { "Content-Type": "application/json", ...headers }, body: JSON.stringify(data),
    });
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
    assert.equal((await session(browser)).status, 503);
    const settingsDir = join(dir, "SilkyRoad", "SMC");
    await setLogin(settingsDir, credentials.username, password);
    assert.equal(readFileSync(join(settingsDir, "portal-login.json"), "utf8").includes(password), false);
    assert.equal((await session(browser, {})).status, 401);
    assert.equal((await session(browser, { ...credentials, username: "other" })).status, 401);
    assert.equal((await session(browser, { ...credentials, password: "wrong" })).status, 401);
    assert.equal((await fetch(base + "/api/overview")).status, 401);
    const issued = await session(browser);
    assert.equal(issued.status, 200);
    assert.equal(issued.headers.get("cache-control"), "no-store");
    const { key } = await issued.json();
    assert.match(key, /^[a-f0-9]{64}$/);
    assert.equal(String(output[0]).includes(key) || html.includes(key), false);
    const headers = { Authorization: "Bearer " + key, Origin: base, "Content-Type": "application/json" };
    const pvpUrl = base + "/api/pvp";
    const swarm=base+"/api/swarm";
    assert.match(html,/href="#swarm"/);
    assert.equal((await fetch(base+"/swarm.js")).status,200);
    assert.equal((await fetch(swarm,{method:"POST",body:"{}"})).status,401);
    assert.equal((await fetch(swarm,{method:"POST",headers:{...headers,Origin:"https://example.invalid"},body:"{}"})).status,403);
    assert.equal((await (await fetch(swarm,{headers})).json()).settings.enabled,false);
    for (const path of ["/api/pvp", "/api/server-health", "/api/parity", "/api/swarm"]) {
        assert.equal((await fetch(base + path)).status, 401);
    }
    assert.equal((await fetch(pvpUrl, {method:"PUT", body:"{}"})).status, 401);
    const parity = base+"/api/parity";
    assert.match(html,/href="#parity"/);
    assert.equal((await fetch(base+"/parity.js")).status,200);
    assert.equal((await fetch(base+"/parity-reviews.json")).status,404);
    assert.equal((await fetch(parity,{method:"PUT",body:"{}"})).status,401);
    const {version,rows} = await (await fetch(parity,{headers})).json();
    const review = {method:"PUT",headers,body:JSON.stringify({...rows[0],owner:"QA",version})};
    assert.equal((await fetch(parity,{...review,headers:{...headers,Origin:"https://example.invalid"}})).status,403);
    assert.equal((await fetch(parity,review)).status,200);
    assert.equal((await fetch(parity,review)).status,409);
    assert.equal((await (await fetch(parity,{headers})).json()).rows[0].owner,"QA");
    const pvp = await (await fetch(pvpUrl,{headers})).json();
    assert.equal(pvp.events.length,8);
    assert.equal(pvp.events[4].source,"server");
    pvp.events[5].source="off";
    const savePvp = () => fetch(pvpUrl, {method:"PUT",headers,body:JSON.stringify(pvp)});
    assert.equal((await savePvp()).status,200);
    assert.equal((await savePvp()).status,409);
    const health = await (await fetch(base+"/api/server-health",{headers})).json();
    assert.ok(health.ram > 0 && health.services.some(row=>row.name==="Game agent"));
    assert.ok(!JSON.stringify(health).includes(key));
    const eventsUrl = base + "/api/seasons";
    assert.equal((await fetch(eventsUrl)).status,401);
    const events = await (await fetch(eventsUrl,{headers})).json();
    assert.equal(events.events.winter.enabled,false);
    assert.equal(events.winter.percent,20);
    const saveEvents = () => fetch(eventsUrl,{method:"PUT",headers,body:JSON.stringify(events)});
    assert.equal((await saveEvents()).status,200);
    assert.equal((await saveEvents()).status,409);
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
    for (const name of ["players", "holdings", "radar", "map-tile", "items", "change", "restart"]) {
        const url = base + "/api/" + name;
        assert.equal((await fetch(url, { method: "POST", body: "{}" })).status, 401);
        assert.equal((await fetch(url, { method: "POST", headers: { ...headers, Origin: "https://elsewhere.invalid" }, body: "{}" })).status, 403);
    }
    assert.equal((await fetch(base + "/api/restart", {method:"POST", headers, body:"{}"})).status, 409);
    assert.equal((await fetch(base + "/api/notice", {
        method: "POST", headers: { ...headers, Origin: "https://example.invalid" }, body: "{}",
    })).status, 403);
    assert.equal((await fetch(base + "/api/notice", { method: "POST", headers, body: "{}" })).status, 400);
    const { settings, fields } = await (await fetch(base + "/api/config", { headers })).json();
    const minimum = "game.caravans.threshold";
    const field = fields.find(f => f.key === minimum);
    assert.deepEqual([field.default, field.min, field.max, field.step], [1000, 1, 1000, 1]);
    assert.match(html, /href="#consignment"/);
    assert.match(html, /id="consignmentMinimum"/);
    const update = { revision: settings.revision, overrides: { "game.loot.rate": 2 }, zones: [] };
    const save = () => fetch(base + "/api/settings", { method: "PUT", headers, body: JSON.stringify(update) });
    for (const invalid of [0, 1001, 0.5]) {
        update.overrides[minimum] = invalid;
        assert.equal((await save()).status, 400);
    }
    update.overrides[minimum] = 40;
    assert.equal((await save()).status, 200);
    assert.equal((await save()).status, 409);
    const stored = JSON.parse(readFileSync(join(dir, "SilkyRoad", "SMC", "smc-settings.json"), "utf8"));
    assert.equal(stored.smc.overrides["game.loot.rate"], 2);
    assert.equal(stored.game.caravans.threshold, 40);
    update.revision = stored.smc.revision;
    delete update.overrides[minimum];
    assert.equal((await save()).status, 200);
    const reset = (await (await fetch(base + "/api/config", { headers })).json()).settings;
    assert.deepEqual(reset.overrides, { "game.loot.rate": 2 });
    assert.equal((await fetch(base + "/api/logout", { method: "POST", headers })).status, 200);
    assert.equal((await fetch(base + "/api/config", { headers })).status, 401);
    const audit = readFileSync(join(settingsDir, "smc-audit.jsonl"), "utf8");
    assert.ok(!audit.includes(password) && !audit.includes(key));
});

test("portal limits guesses and expires sessions on timeout and password reset", async t => {
    const dir = mkdtempSync(join(tmpdir(), "portal-auth-"));
    t.after(() => rmSync(dir, { recursive: true, force: true }));
    let time = 0;
    const auth = localAccess(dir, () => time);
    const user = { username: "Test", password: randomBytes(20).toString("hex") };
    await setLogin(dir, user.username, user.password);
    for (let i = 0; i < 5; i++) {
        assert.equal((await auth.login({ ...user, password: "wrong" }))[0], 401);
    }
    assert.equal((await auth.login(user))[0], 429);
    time += 60000;
    const [, first] = await auth.login(user);
    assert.equal(auth.authorized(first.key), true);
    time += 8 * 3600000;
    assert.equal(auth.authorized(first.key), false);
    const [, second] = await auth.login(user);
    assert.notEqual(first.key, second.key);
    await setLogin(dir, user.username, randomBytes(20).toString("hex"));
    assert.equal(auth.authorized(second.key), false);
});
