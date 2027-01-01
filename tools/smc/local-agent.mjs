import { randomBytes } from "node:crypto";
import { closeSync, openSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { execFile, spawn } from "node:child_process";
import { once } from "node:events";
import { setTimeout as delay } from "node:timers/promises";
import { agentStatus, localListeners } from "./supervisor.mjs";
import { promisify } from "node:util";
import { fileURLToPath } from "node:url";

// Keep aligned with the Rust management router's DefaultBodyLimit.
export const AGENT_BODY_LIMIT = 2048;
const run = promisify(execFile);
const script = fileURLToPath(new URL("./Restart-LocalAgent.ps1", import.meta.url));
async function restartAgent(pid) {
    if (process.platform !== "win32") throw new Error("Windows required");
    const cwd = process.env.SILKROAD_SMC_ROOT || fileURLToPath(new URL("../../", import.meta.url));
    const dir = join(process.env.LOCALAPPDATA, "SilkyRoad", "SMC");
    const settings = join(dir, "smc-settings.json");
    JSON.parse(readFileSync(settings, "utf8"));
    const log = openSync(join(dir, "agent-" + Date.now() + ".log"), "ax");
    let child;
    try {
        await run("powershell.exe", ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass",
            "-File", script, "-AgentPid", String(pid)], { windowsHide: true, timeout: 115000 });
        child = spawn(join(cwd, "target", "debug", "silkroad-agent.exe"), [], {
            cwd, detached: true, windowsHide: true, stdio: ["ignore", log, log],
            env: { ...process.env, RUST_LOG: "info", SKRILLAX_SMC_SETTINGS: settings },
        });
        await once(child, "spawn");
        child.unref();
    } finally { closeSync(log); }
    const deadline = Date.now() + 95000;
    while (Date.now() < deadline && child.exitCode === null && !child.signalCode) {
        await delay(750);
        const rpc = await agentStatus({host: "127.0.0.1", port: 15337});
        if (!rpc?.healthy || !rpc.accepting) continue;
        const listeners = await localListeners();
        if (listeners?.get("127.0.0.1:15780") === child.pid &&
            listeners.get("127.0.0.1:15337") === child.pid) return child.pid;
    }
    throw new Error("Replacement agent not ready.");
}

export function agentKey(dir) {
    const path = join(dir, "agent.key");
    try {
        writeFileSync(path, randomBytes(32).toString("hex"), { flag: "wx", mode: 0o600 });
    } catch (e) { if (e.code !== "EEXIST") throw e; }
    const key = readFileSync(path, "utf8");
    if (!/^[0-9a-f]{64}$/.test(key)) throw new Error("Check the local agent key.");
    return key;
}

export function localAgent(key, status, audit, restart = restartAgent, request = fetch) {
    let restarting = false;
    let changes = 0;
    let last = null;
    const error = (status, error) => [status, { error }];
    return {
        get restarting() { return restarting; },
        get state() { return { restarting, last }; },
        // Internal timer only. The browser's manual restart always requires idle.
        async scheduledRestart(run) {
            if (changes || restarting) return "busy";
            restarting = true;
            try {
                const current = await status();
                if (!current?.agent || !current.database || !current.gateway ||
                    !current.rpc?.healthy || !current.rpc.accepting ||
                    !(Math.abs(Date.now() - current.checked) < 10000)) return "blocked";
                return await run(current.pids.agent);
            } finally { restarting = false; }
        },
        async call(action, body, revision) {
            if (restarting) return error(409, "The game agent is restarting.");
            if (action === "restart") {
                if (changes || !revision || body?.revision !== revision) {
                    return error(409, "Finish player changes and refresh the saved settings first.");
                }
                restarting = true;
                try {
                    const current = await status();
                    const rpc = current?.rpc;
                    const pid = current?.pids?.agent;
                    if (!Number.isSafeInteger(pid) || pid < 1 || !current.agent || !current.database ||
                        !rpc?.healthy || !rpc.accepting || !Number.isSafeInteger(rpc.sessions) || rpc.sessions < 0 ||
                        rpc.sessions !== (rpc.offline_hunters ?? 0) || rpc.reservations !== 0 ||
                        !(Math.abs(Date.now() - current.checked) < 10000)) {
                        return error(409, "Agent unavailable or busy. All players and pending logins must clear first.");
                    }
                    audit("agent-restart-request", { pid, revision });
                    const next = await restart(pid);
                    if (!Number.isSafeInteger(next) || next < 1 || next === pid) throw new Error();
                    last = { ok: true, pid: next, revision, time: Date.now() };
                    audit("agent-restarted", last);
                    return [200, last];
                } catch {
                    last = { ok: false, time: Date.now() };
                    audit("agent-restart-unconfirmed", last);
                    return error(409, "Restart blocked or unconfirmed. Check the service status and local agent logs.");
                } finally { restarting = false; }
            }
            if (!["players", "holdings", "radar", "items", "drops", "change", "crest", "portraits", "map-tile", "world-report", "bot-chat", "bot-maps", "bot-character"].includes(action)) return error(404, "Unknown operation.");
            const chatSend = action === "bot-chat" && body?.send != null;
            const training = action === "bot-character" && body?.op !== "view";
            const write = (action === "drops" && body?.action === "save") || training || action === "change" || action === "crest" || chatSend;
            if (write) changes++;
            try {
                const json = JSON.stringify(body);
                if (!json || Buffer.byteLength(json) > AGENT_BODY_LIMIT) return error(413, "Game request too large.");
                const res = await request("http://127.0.0.1:15337/smc/" + action, {
                    method: "POST", redirect: "error", signal: AbortSignal.timeout(30000),
                    headers: { "Content-Type": "application/json", Authorization: "Bearer " + key },
                    body: json,
                });
                if (res.status === 413) return error(413, "Game request too large.");
                if (res.status === 422) return error(400, "Check the submitted values.");
                if (![200, 400, 409, 503].includes(res.status)) throw new Error();
                if(action==="bot-chat" && !res.ok)return error(res.status,"Chat unavailable. Refresh and check the current session.");
                const data = await res.json();
                if (action === "drops" && write && res.ok) audit("monster-drop", { monster: body.monster, item: body.item, ppm: body.ppm });
                else if (training && res.ok) audit("bot-character", { character: data.id, operation: body.op });
                else if (write && !chatSend && res.ok) audit(action==="crest"?"guild-crest":"player-change", { character: data.id, request: body.request });
                return [res.status, data];
            } catch {
                if (action === "drops" && write) return error(503, "Result unknown. Reload the monster before retrying.");
                if (chatSend) return error(503, "Delivery unknown. Check chat before retrying.");
                return error(503, write ? "Result unknown. Check the character before retrying." :
                    "Local agent unavailable. Check that the updated agent is running.");
            } finally { if (write) changes--; }
        },
    };
}
