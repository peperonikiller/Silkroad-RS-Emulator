import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";
import { randomUUID } from "node:crypto";
import { setImmediate } from "node:timers/promises";

test("pouch review follows selection, confirms only the free space and disables a full pouch", async () => {
    const read = name => readFileSync(new URL("./ui/local." + name, import.meta.url), "utf8");
    const element = () => ({
        children: [], dataset: {}, append() {}, reset() {}, replaceChildren() {}, showModal() {},
        querySelectorAll() { return []; }, addEventListener() {},
    });
    const ui = Object.fromEntries([...read("html").matchAll(/\bid="([^"]+)"/g)].map(m => [m[1], element()]));
    const controls = [ui.boxAmount, ui.addBoxes, ui.fillPouch];
    ui.players.querySelectorAll = () => controls;
    const sent = [];
    const app = vm.createContext({
        document: Object.assign(new EventTarget(), { getElementById: id => ui[id], createElement: element }),
        MutationObserver: class { observe() {} },
        window: { addEventListener() {} }, location: {}, setInterval() {}, crypto: { randomUUID }, AbortSignal,
        fetch: async (path, options) => {
            assert.equal(path, "/api/change");
            const body = JSON.parse(options.body);
            sent.push(body);
            return { ok: true, json: async () => ({ id: body.id, revision: "2", level: 50, sp: 0, gold: "0",
                pouch: { slots: 8, boxes: 40, capacity: 40, blocked: "Full" } }) };
        },
    });
    vm.runInContext(read("js") + "\nadmin = true;", app);
    const select = (id, busy = false) => app.selectCharacter({ id, busy, name: "Example", revision: "1",
        level: 50, gold: "0", sp: 0, pouch: { slots: 8, boxes: 7, capacity: 40 } });
    const confirm = async () => {
        ui.confirm.returnValue = "apply";
        ui.confirm.onclose();
        await setImmediate();
    };
    select(1, true);
    assert.ok(controls.every(c => c.disabled));
    select(2);
    assert.equal(ui.boxAmount.max, "33");
    ui.boxAmount.valueAsNumber = 5;
    ui.specialty.onsubmit({ preventDefault() {} });
    assert.match(ui.confirmDetail.textContent, /7 → 12 of 40/);
    select(3);
    await confirm();
    assert.equal(sent.length, 0);
    ui.fillPouch.onclick();
    assert.match(ui.confirmDetail.textContent, /7 → 40 of 40/);
    assert.equal(sent.length, 0);
    await confirm();
    assert.equal(sent.length, 1);
    assert.equal(sent[0].id, 3);
    assert.deepEqual(sent[0].action, { kind: "Specialty", quantity: 33, capacity: 40 });
    assert.equal(ui.pouchCount.textContent, "40 / 40");
    assert.ok(controls.every(c => c.disabled));
});
