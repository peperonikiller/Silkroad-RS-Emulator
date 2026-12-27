import { execFile, spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { createConnection } from "node:net";
import { join } from "node:path";
import { promisify } from "node:util";
import { setTimeout as sleep } from "node:timers/promises";

const readyMessage = "SKRILLAX_SMC_READY";
const runFile = promisify(execFile);

export async function localListeners() {
    if (process.platform !== "win32") return null;
    try {
        const { stdout } = await runFile(join(process.env.SystemRoot, "System32", "netstat.exe"),
            ["-ano", "-p", "TCP"], { windowsHide: true, timeout: 2000 });
        const listeners = new Map();
        for (const line of stdout.split("\n")) {
            const [protocol, local, remote, , pid] = line.trim().split(/\s+/);
            if (protocol === "TCP" && remote === "0.0.0.0:0" && Number(pid) > 0) {
                listeners.set(local, Number(pid));
            }
        }
        return listeners;
    } catch {
        return null;
    }
}

export async function checkEndpoint(endpoint, listeners) {
    if (!listeners) return { reachable: await tcpReachable(endpoint), pid: null };
    // Windows does not list every listener on some machines, so a missing one is tried.
    const pid = listeners.get(endpoint.host + ":" + endpoint.port)
        ?? listeners.get("0.0.0.0:" + endpoint.port) ?? null;
    return { reachable: pid !== null || await tcpReachable(endpoint), pid };
}

export function tcpReachable({ host, port }) {
    return new Promise((resolve) => {
        const socket = createConnection({ host, port });
        const finish = (reachable) => {
            socket.destroy();
            resolve(reachable);
        };
        socket.setTimeout(1200);
        socket.once("connect", () => finish(true));
        socket.once("timeout", () => finish(false));
        socket.once("error", () => finish(false));
    });
}

export async function agentStatus({ host, port }) {
    try {
        const response = await fetch("http://" + host + ":" + port + "/status", {
            signal: AbortSignal.timeout(1500),
            redirect: "error",
        });
        if (!response.ok) return null;
        const status = await response.json();
        if (typeof status.healthy !== "boolean") return null;
        return {
            healthy: status.healthy,
            accepting: status.accepting ?? status.healthy,
            population: status.population ?? null,
            sessions: status.sessions ?? null,
            offline_hunters: status.offline_hunters ?? 0,
            reservations: status.reservations ?? null,
            world: status.world ?? null,
        };
    } catch {
        return null;
    }
}

export class Supervisor {
    constructor(profile, overlayPath, audit) {
        this.profile = profile;
        this.overlayPath = overlayPath;
        this.audit = audit;
        this.log = [];
        this.services = { agent: { phase: "stopped" }, gateway: { phase: "stopped" } };
        this.job = null;
        this.error = null;
    }

    appendLog(service, stream, text) {
        this.log.push({ service, stream, text: text.slice(0, 2000), at: new Date().toISOString() });
        if (this.log.length > 600) this.log.shift();
    }

    snapshot() {
        return Object.fromEntries(Object.entries(this.services).map(([name, service]) => [name, {
            phase: service.phase,
            pid: service.child?.pid ?? null,
            since: service.since ?? null,
            exit: service.exit ?? null,
            appliedRevision: service.appliedRevision ?? null,
        }]));
    }

    async start(name, revision) {
        const current = this.services[name];
        if (current.phase === "running") return false;
        if (current.child) throw new Error("الخدمة ما زالت تنهي الجلسات أو الحفظ.");
        const listeners = await localListeners();
        if (!(await checkEndpoint(this.profile.database, listeners)).reachable) {
            throw new Error("منفذ PostgreSQL لا يستجيب.");
        }
        const port = this.profile[name];
        const endpoints = name === "agent" ? [port, this.profile.rpc] : [port];
        if ((await Promise.all(endpoints.map((endpoint) => checkEndpoint(endpoint, listeners))))
            .some((result) => result.reachable)) {
            throw new Error("أحد منافذ " + name + " مستخدم بالفعل.");
        }

        const env = {
            ...process.env,
            PGPORT: String(this.profile.database.port),
            RUST_LOG: "info",
            SKRILLAX_SMC_CHILD: "1",
            SKRILLAX_SMC_SETTINGS: this.overlayPath,
        };
        const child = spawn(this.profile.executables[name], [], {
            cwd: this.profile.directory,
            env,
            stdio: ["pipe", "pipe", "pipe"],
            windowsHide: true,
        });
        const service = { child, phase: "starting", since: new Date().toISOString() };
        this.services[name] = service;
        child.stdin.on("error", (error) => this.appendLog(name, "stderr", error.message));
        service.done = new Promise((resolve) => {
            child.once("error", (error) => this.appendLog(name, "stderr", error.message));
            child.once("close", (code, signal) => {
                service.exit = { code, signal };
                service.phase = code === 0 && service.phase === "stopping" ? "stopped" : "failed";
                service.child = null;
                this.appendLog(name, "system", "Process exited · " + (code ?? signal ?? "spawn failed"));
                resolve();
            });
        });
        for (const [stream, pipe] of [["stdout", child.stdout], ["stderr", child.stderr]]) {
            createInterface({ input: pipe }).on("line", (line) => {
                if (stream === "stdout" && line === readyMessage) {
                    service.ready = true;
                } else {
                    this.appendLog(name, stream, line);
                }
            });
        }

        const until = Date.now() + 90000;
        while (service.phase === "starting" && !service.ready && Date.now() < until) await sleep(100);
        if (service.phase === "starting" && service.ready) {
            const startedListeners = await localListeners();
            const bound = await Promise.all(endpoints.map((endpoint) => checkEndpoint(endpoint, startedListeners)));
            if (service.phase === "starting" && bound.every(({ reachable, pid }) =>
                reachable && (pid === null || pid === child.pid))) {
                service.phase = "running";
                service.appliedRevision = revision;
                return true;
            }
            this.requestStop(name);
            throw new Error("منافذ " + name + " لا تطابق ملف التشغيل. راجع إعدادات الاستماع.");
        }
        this.requestStop(name);
        throw new Error("تعذر تشغيل " + name + ". راجع سجل الخدمة.");
    }

    requestStop(name) {
        const service = this.services[name];
        if (service.child && service.phase !== "stopping") {
            service.phase = "stopping";
            service.child.stdin.end("stop\n");
        }
        return service.done;
    }

    async stop(name) {
        const service = this.services[name];
        if (!service.child) return;
        await this.requestStop(name);
        if (service.phase === "failed") throw new Error("خرجت خدمة " + name + " بخطأ أثناء الإيقاف.");
    }

    async run(action, target, revision) {
        if (target === "agent" && action !== "start" && this.services.gateway.child) {
            throw new Error("أوقف Gateway أولًا أو استخدم أمر السيرفر بالكامل.");
        }

        const starting = target === "stack" ? ["agent", "gateway"] : [target];
        if (action !== "start") {
            for (const service of [...starting].reverse()) await this.stop(service);
        }
        if (action === "stop") return;

        if (target === "gateway" && this.services.agent.phase !== "running") {
            throw new Error("شغّل Agent أولًا.");
        }
        const started = [];
        try {
            for (const service of starting) {
                if (await this.start(service, revision)) started.push(service);
            }
        } catch (error) {
            for (const service of started.reverse()) this.requestStop(service);
            throw error;
        }
    }

    dispatch(action, target, revision) {
        if (this.job) throw new Error("يوجد أمر تشغيل قيد التنفيذ.");
        this.error = null;
        this.job = { action, target };
        this.audit("requested", this.job);
        const result = this.run(action, target, revision)
            .then(() => this.audit("completed", { action, target }))
            .catch((error) => {
                this.error = error.message;
                this.audit("failed", { action, target, error: this.error });
            })
            .finally(() => { this.job = null; });
        return result;
    }
}
