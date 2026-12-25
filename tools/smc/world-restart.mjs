import { spawn, execFile } from "node:child_process";
import { once } from "node:events";
import { closeSync, openSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { isIPv4 } from "node:net";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { shardAdmin } from "./notices.mjs";
import { agentStatus, localListeners } from "./supervisor.mjs";

const run = promisify(execFile);
const worker = fileURLToPath(import.meta.url);
const rpc = () => agentStatus({ host: "127.0.0.1", port: 15337 });
const address = port => "127.0.0.1:" + port;
const executable = (root, service) => join(root, "target", "debug", "silkroad-" + service + ".exe");

// The shard broadcasts shutdown to every registered game node, including
// gateways. Support only the two-node loopback layout the console can restore.
// The node may advertise its public NAT address while both local ports
// still belong to our agent. Never use that address to contact a service.
export function advertisedAgent(config) {
    const top = config.replace(/^\uFEFF/, "").split(/^\s*\[/m, 1)[0];
    const match = top.match(/^\s*external-address\s*=\s*"([0-9.]+):15780"\s*(?:#.*)?$/m);
    if (match && isIPv4(match[1]) && /^\s*listen-address\s*=\s*"127\.0\.0\.1"\s*(?:#.*)?$/m.test(top)
        && /^\s*listen-port\s*=\s*15780\s*(?:#.*)?$/m.test(top)) return match[1] + ":15780";
    return address(15780);
}

export function localPair(nodes, advertised = address(15780)) {
    return Array.isArray(nodes) && nodes.length === 2 &&
        nodes.some(n => n.node_kind === "Agent" && [address(15780), advertised].includes(n.service_addr)) &&
        nodes.some(n => n.node_kind === "GameServer" && n.service_addr === address(16001));
}

export async function inspectWorld(root, dir, agent) {
    if (process.platform !== "win32") throw new Error("Windows required");
    JSON.parse(readFileSync(join(dir, "smc-settings.json"), "utf8"));
    for (const file of ["Media.pk2", "Data.pk2"]) {
        if (!statSync(join(root, "Silkroad", file)).size) throw new Error("Missing game data");
    }
    const listeners = await localListeners();
    const owner = port => listeners.get(address(port));
    const pids = { agent, gameserver: owner(16001), shard: owner(15900) };
    if (!agent || agent !== owner(15337) || agent !== owner(15780) || !pids.shard ||
        pids.shard !== owner(15890) || !pids.gameserver) throw new Error("Unexpected ports");
    const { stdout } = await run(join(process.env.SystemRoot, "System32", "WindowsPowerShell", "v1.0", "powershell.exe"),
        ["-NoProfile", "-NonInteractive", "-Command",
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-Process -Name silkroad-agent,silkroad-gameserver,silkroad-shard | Select-Object Id,Path | ConvertTo-Json -Compress"],
        { windowsHide: true, timeout: 7000 });
    const processes = JSON.parse(stdout.replace(/^\uFEFF/, ""));
    for (const [name, pid] of Object.entries(pids)) {
        const path = executable(root, name);
        if (!statSync(path).size || !processes.some(p => p.Id === pid && p.Path?.toLowerCase() === path.toLowerCase())) {
            throw new Error("Unexpected service ownership");
        }
    }
    const call = shardAdmin(join(root, "configs", "cluster", "shard.toml"));
    const status = await rpc();
    const advertised = advertisedAgent(readFileSync(join(root, "configs", "agent_server.toml"), "utf8"));
    if (!status?.healthy || !status.accepting || !localPair((await call("cluster/status")).nodes, advertised)) {
        throw new Error("Unexpected cluster");
    }
    return { pids, call, advertised };
}

function active(pid) {
    try { process.kill(pid, 0); return true; } // Only a liveness query.
    catch (e) { return e.code !== "ESRCH"; }
}

async function until(check, timeout) {
    const end = performance.now() + timeout;
    do {
        if (await check()) return true;
        await sleep(750);
    } while (performance.now() < end);
    return false;
}

async function start(root, dir, name) {
    const log = openSync(join(dir, name + "-" + Date.now() + ".log"), "ax");
    try {
        const env = { ...process.env, RUST_LOG: "info" };
        if (name === "agent") env.SKRILLAX_SMC_SETTINGS = join(dir, "smc-settings.json");
        const child = spawn(executable(root, name), [], {
            cwd: root, detached: true, windowsHide: true, stdio: ["ignore", log, log], env,
        });
        await once(child, "spawn");
        child.unref();
        return child.pid;
    } finally { closeSync(log); }
}

export async function restartPair({ pids, call, advertised, launch, alive = active, ports = localListeners, health = rpc, wait = until }) {
    // A lost HTTP reply can still mean shutdown was delivered. Never resend it.
    try {
        await call("shutdown", { method: "POST", body: JSON.stringify({ reason: "Scheduled server restart" }) });
    } catch { /* Inspect both original processes below. */ }
    const stopped = await wait(() => !alive(pids.agent) && !alive(pids.gameserver), 150000);
    const free = await ports();
    if (!free || free.get(address(15900)) !== pids.shard) return "unconfirmed";
    // On partial delivery recover whichever node exited. Never replace a
    // still-running process or launch over a port claimed by another service.
    let world = pids.gameserver;
    if (!alive(world)) {
        if (free.has(address(16001))) return "unconfirmed";
        world = await launch("gameserver");
    }
    if (!await wait(async () => (await ports())?.get(address(16001)) === world, 60000)) return "unconfirmed";
    if (alive(pids.agent)) return "unconfirmed";
    const current = await ports();
    if (!current || current.has(address(15780)) || current.has(address(15337))) return "unconfirmed";
    const agent = await launch("agent");
    const healthy = await wait(async () => {
        const state = await health();
        if (!state?.healthy || !state.accepting) return false;
        const owners = await ports();
        return owners?.get(address(15337)) === agent && owners.get(address(15780)) === agent &&
            owners.get(address(16001)) === world && localPair((await call("cluster/status")).nodes, advertised);
    }, 95000);
    return stopped && healthy ? "success" : "unconfirmed";
}

// Run recovery separately so closing the console after shutdown cannot
// interrupt the sequence. Only pass local paths, the observed PID and due time.
export async function scheduledWorldRestart(root, dir, pid, at) {
    const { stdout } = await run(process.execPath, [worker, "--scheduled", root, dir, String(pid), String(at)],
        { windowsHide: true });
    return stdout.trim() === "success" ? "success" : stdout.trim() === "blocked" ? "blocked" : "unconfirmed";
}

if (process.argv[1] === worker && process.argv[2] === "--scheduled") {
    const [, , , root, dir, pid, at] = process.argv;
    let result = "blocked";
    try {
        const context = await inspectWorld(root, dir, Number(pid));
        if (Date.now() >= Number(at) && Date.now() - Number(at) < 25000) {
            result = "unconfirmed";
            result = await restartPair({ ...context, launch: name => start(root, dir, name) });
        }
    } catch { /* Never expose local paths or admin credentials in the UI. */ }
    console.log(result);
}
