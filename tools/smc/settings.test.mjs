import assert from "node:assert/strict";
import test from "node:test";
import { agentOverlay, validateSettings } from "./settings.mjs";

test("agent overlays retain zero rates and close the union of closed groups", () => {
    const settings = validateSettings({
        overrides: { "game.drop.experience": 0, "game.drop.sp-experience": 2.5, "game.max-level": 80 },
        zones: [
            { name: "City", regions: [10, 11, 10], closed: true },
            { name: "Road", regions: [11, 12], closed: false },
            { name: "Fort", regions: [11, 13], closed: true },
        ],
    });
    assert.deepEqual(agentOverlay(settings), {
        game: { drop: { experience: 0, "sp-experience": 2.5 }, "max-level": 80, "disabled-regions": [10, 11, 13] },
    });
});

test("reopened groups explicitly clear the disabled list", () => {
    const settings = validateSettings({ overrides: {}, zones: [{ name: "City", regions: [25000], closed: false }] });
    assert.deepEqual(agentOverlay(settings), { game: { "disabled-regions": [] } });
    assert.deepEqual(agentOverlay(validateSettings({ overrides: {}, zones: [] })), {});
});

test("invalid rates, identifiers and arbitrary config keys are rejected", () => {
    for (const overrides of [
        { "game.drop.experience": -1 }, { "game.drop.sp-experience": Infinity },
        { "game.max-level": 1.5 }, { "game.loot.rate": "2" }, { "database.host": "remote" },
    ]) assert.throws(() => validateSettings({ overrides, zones: [] }));
    assert.throws(() => validateSettings({ overrides: {}, zones: [{ name: "City", regions: [65536], closed: true }] }));
});

test("caravan overrides are bounded integers and reach the game configuration", () => {
    const config = overrides => agentOverlay(validateSettings({overrides,zones:[]}));
    assert.deepEqual(config({"game.caravans.threshold":40,"game.caravans.consign-tickets":0}).game.caravans,
        {threshold:40,"consign-tickets":0});
    for (const invalid of [{"game.caravans.threshold":0},{"game.caravans.target-tickets":101},
        {"game.caravans.target-stones":0.5},{"game.caravans.countdown":-1}]) {
        assert.throws(()=>config(invalid));
    }
});

test("server slots have one shared integer limit", async () => {
    const { fields } = await import("./settings.mjs");
    const key = "max-player-count";
    assert.equal(fields.find(f => f.key === key).default, 1000);
    const slots = n => agentOverlay(validateSettings({ overrides: { [key]: n }, zones: [] }))[key];
    for (const n of [1, 1000, 10000]) assert.equal(slots(n), n);
    for (const n of [0, 1.5, 10001]) assert.throws(() => slots(n));
});
