import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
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
    const secret = readFileSync(join(dir, "SilkyRoad", "SMC", "session.key"), "utf8").trim();
    assert.equal(String(output[0]).includes(secret), false);
    const headers = { Authorization: "Bearer " + secret, Origin: base, "Content-Type": "application/json" };
    const home = await fetch(base);
    assert.equal(home.status, 200);
    assert.match(await home.text(), /Server notices/);
    assert.equal((await fetch(base + "/api/config")).status, 401);
    assert.equal((await fetch(base + "/api/notice", { method: "POST", body: "{}" })).status, 401);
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
