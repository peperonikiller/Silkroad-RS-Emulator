import test from "node:test";
import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { noticeSender } from "./notices.mjs";

function fixture(t, agents = true) {
    const dir = mkdtempSync(join(tmpdir(), "smc-test-"));
    t.after(() => rmSync(dir, { recursive: true, force: true }));
    const file = join(dir, "shard.toml");
    writeFileSync(file, 'admin_token = "test"\nadmin_listen_addr = "127.0.0.1:15900"\n');
    const sent = [], events = [];
    const send = noticeSender(file, (...entry) => events.push(entry), async (url, options) => {
        assert.equal(options.headers.Authorization, "Bearer test");
        assert.equal(options.redirect, "error");
        if (url.endsWith("/cluster/status")) {
            return Response.json({ nodes: [{ node_kind: agents ? "Agent" : "GameServer" }] });
        }
        assert.equal(url, "http://127.0.0.1:15900/admin/notice");
        assert.equal(options.method, "POST");
        sent.push(JSON.parse(options.body));
        return Response.json({ ok: true, notified_nodes: 2 });
    });
    return { file, send, sent, events };
}

test("only clean single-line notices can be sent once to the local shard", async t => {
    const { send, sent, events } = fixture(t);
    const id = randomUUID();
    for (const message of [null, " ", "a\nb", "x\0", "é".repeat(121), "\ud800"]) {
        assert.equal((await send({ id, message }))[0], 400);
    }
    const message = "é".repeat(120);
    assert.equal((await send({ id, message, url: "untrusted" }))[0], 200);
    assert.equal((await send({ id, message }))[0], 409);
    assert.equal((await send({ id: randomUUID(), message }))[0], 429);
    assert.deepEqual(sent, [{ message }]);
    assert.deepEqual(events, [["notice-accepted", { id, bytes: 240, nodes: 2 }]]);
});

test("an absent agent or invalid shard configuration cannot broadcast", async t => {
    const { file, send, sent } = fixture(t, false);
    const body = { id: randomUUID(), message: "Hello" };
    assert.equal((await send(body))[0], 503);
    writeFileSync(file, 'admin_token = "test"\nadmin_listen_addr = "0.0.0.0:15900"');
    assert.equal((await send(body))[0], 502);
    assert.deepEqual(sent, []);
});
