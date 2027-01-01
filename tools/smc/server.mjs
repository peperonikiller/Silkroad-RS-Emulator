import { jsonBody, RequestError } from "./request.mjs";
import { createServer } from "node:http";
import { spawn } from "node:child_process";
import { randomBytes, timingSafeEqual } from "node:crypto";
import { appendFileSync, existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { isIPv4 } from "node:net";
import { resolve, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { healthMonitor } from "./health.mjs";
import { pvpManager } from "./pvp.mjs";
import { parityTracker } from "./parity.mjs";
import { swarmManager } from "./swarm.mjs";
import { localControl } from "./swarm-ipc.mjs";
import { manager as seasonalManager } from "./seasons.mjs";
import { agentOverlay, fields, validateSettings } from "./settings.mjs";
import { systems } from "./systems.mjs";
import { noticeSender } from "./notices.mjs";
import { AGENT_BODY_LIMIT, agentKey, localAgent } from "./local-agent.mjs";
import { localAccess } from "./auth.mjs";
import { scheduler } from "./scheduler.mjs";
import { scheduledWorldRestart } from "./world-restart.mjs";
import { agentStatus, checkEndpoint, localListeners, Supervisor } from "./supervisor.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, "../..");
const { values: args } = parseArgs({ options: {
    local: { type: "boolean" },
    profile: { type: "string" },
    open: { type: "boolean" },
    port: { type: "string", default: "17888" },
} });

function port(value, label) {
    const parsed = Number(value);
    if (!Number.isInteger(parsed) || parsed < 1 || parsed > 65535) throw new Error("Invalid " + label);
    return parsed;
}

function endpoint(host, value, label) {
    if (!isIPv4(host)) throw new Error(label + " requires an IPv4 address");
    return { host, port: port(value, label) };
}

function readJson(path) {
    return JSON.parse(readFileSync(path, "utf8").replace(/^\uFEFF/, ""));
}

function profileFromFile(path) {
    const raw = readJson(path);
    if (typeof raw.directory !== "string" || !raw.directory) throw new Error("Set directory in the SMC profile.");
    const directory = resolve(dirname(resolve(path)), raw.directory);
    for (const name of ["agent", "gateway"]) {
        if (!existsSync(join(directory, "configs", name + "_server.toml"))) {
            throw new Error("Missing configs/" + name + "_server.toml in " + directory);
        }
    }
    const suffix = process.platform === "win32" ? ".exe" : "";
    const executable = (name) => raw.executables?.[name]
        ? resolve(dirname(resolve(path)), raw.executables[name])
        : join(repo, "target", "debug", "silkroad-" + name + suffix);
    const host = raw.listenHost ?? "127.0.0.1";
    const profile = {
        directory,
        name: raw.name ?? "Managed",
        agent: endpoint(host, raw.agentPort, "Agent port"),
        gateway: endpoint(host, raw.gatewayPort, "Gateway port"),
        rpc: endpoint("127.0.0.1", raw.rpcPort, "Agent RPC port"),
        database: endpoint("127.0.0.1", raw.postgresPort, "PostgreSQL port"),
        executables: { agent: executable("agent"), gateway: executable("gateway") },
    };
    const ports = [profile.agent.port, profile.gateway.port, profile.rpc.port, profile.database.port];
    if (new Set(ports).size !== ports.length) throw new Error("Choose distinct service ports.");
    return profile;
}

function observedDeployment() {
    const receiptPath = join(repo, "target", "public-client-test", "runtime-state.json");
    if (!existsSync(receiptPath)) return null;
    const receipt = readJson(receiptPath);
    return {
        name: "السيرفر الحالي",
        agent: endpoint(receipt.ip, receipt.agentPort, "Agent port"),
        gateway: endpoint(receipt.ip, receipt.gatewayPort, "Gateway port"),
        rpc: endpoint("127.0.0.1", receipt.rpcPort, "Agent RPC port"),
        database: endpoint("127.0.0.1", receipt.postgresPort, "PostgreSQL port"),
    };
}

function statusOf(profile) {
    let cached;
    let refresh;
    return () => {
        if (cached && Date.now() - cached.checked < 4000) return Promise.resolve(cached);
        refresh ??= (async () => {
            const listeners = await localListeners();
            // A TCP probe would start a game handshake on each status refresh.
            if (!listeners && args.local && process.platform === "win32") {
                if (cached) return cached;
                throw new Error("Service list unavailable.");
            }
            const [gateway, agent, database, rpc] = await Promise.all([
                checkEndpoint(profile.gateway, listeners),
                checkEndpoint(profile.agent, listeners),
                checkEndpoint(profile.database, listeners),
                agentStatus(profile.rpc),
            ]);
            cached = {
                gateway: gateway.reachable, agent: agent.reachable, database: database.reachable,
                pids: { gateway: gateway.pid, agent: agent.pid, database: database.pid },
                rpc, checked: Date.now(),
            };
            return cached;
        })().finally(() => { refresh = null; });
        return refresh;
    };
}

if (args.local && args.profile) throw new Error("Choose local monitoring or a managed profile.");
const localDir = args.local && join(process.env.LOCALAPPDATA, "SilkyRoad", "SMC");
if (localDir) mkdirSync(localDir, { recursive: true, mode: 0o700 });
const observed = args.local ? {
    name: "Local server",
    agent: endpoint("127.0.0.1", 15780, "Agent"),
    gateway: endpoint("127.0.0.1", 15779, "Gateway"),
    rpc: endpoint("127.0.0.1", 15337, "Agent RPC"),
    database: endpoint("127.0.0.1", 5432, "PostgreSQL"),
} : observedDeployment();
const managed = args.profile ? profileFromFile(args.profile) : null;
const settingsDir = localDir || managed?.directory;
const overlayPath = settingsDir && join(settingsDir, "smc-settings.json");

function audit(event, detail) {
    try {
        appendFileSync(join(settingsDir, "smc-audit.jsonl"),
            JSON.stringify({ at: new Date().toISOString(), event, ...detail }) + "\n");
    } catch (error) {
        console.error("Could not write SMC audit:", error.message);
    }
}

function writeSettings(settings) {
    const stored = { ...settings, revision: randomBytes(12).toString("hex") };
    const temporary = overlayPath + "." + process.pid + ".tmp";
    const document = { ...agentOverlay(settings), smc: stored };
    writeFileSync(temporary, JSON.stringify(document, null, 2) + "\n");
    renameSync(temporary, overlayPath);
    return stored;
}

let settings = null;
if (settingsDir) {
    if (existsSync(overlayPath)) {
        const stored = readJson(overlayPath).smc;
        settings = { ...validateSettings(stored), revision: stored.revision };
    } else {
        settings = writeSettings({ overrides: {}, zones: [] });
    }
}

const supervisor = managed && new Supervisor(managed, overlayPath, audit);
const observedStatus = observed && statusOf(observed);
const managedStatus = managed && statusOf(managed);
const localRoot = process.env.SILKROAD_SMC_ROOT || repo;
const sendNotice = args.local && noticeSender(join(localRoot, "configs", "cluster", "shard.toml"), audit);
const agent = args.local && localAgent(agentKey(localDir), observedStatus, audit);
const schedule = args.local && scheduler({
    file: join(localDir, "restart-" + Number(args.port) + ".json"),
    audit, notice: sendNotice,
    restart: at => agent.scheduledRestart(pid => scheduledWorldRestart(localRoot, localDir, pid, at)),
});

const pvp = args.local && pvpManager(localDir);
const parity = args.local && parityTracker(localDir);
const swarm = args.local && swarmManager(localDir, localRoot, join(here, process.platform==="win32"?"swarm.exe":"swarm"), audit);
if(swarm)localControl(localDir,swarm,audit);
const health = args.local && healthMonitor(localRoot, observedStatus);
const seasons = args.local && seasonalManager(localDir,agent);
const access = args.local && localAccess(localDir);
const siteFile = args.local && join(localDir, "community.json");
const community = siteFile && existsSync(siteFile) && await (await import("./community/index.mjs")).site({
    agent, settings: readJson(siteFile), root: localRoot, dir: localDir, observe: observedStatus, reply, jsonBody,
});
const secret = !args.local && randomBytes(32).toString("hex");
const host = "127.0.0.1:" + port(args.port, "SMC port");
const staticFiles = new Map([
    ...(args.local ? ["operations.js","parity.js","swarm.js"].map(file=>["/"+file,[file,"text/javascript; charset=utf-8"]]) : []),
    ["/", [args.local ? "local.html" : "index.html", "text/html; charset=utf-8"]],
    ["/smc.css", [args.local ? "local.css" : "smc.css", "text/css; charset=utf-8"]],
    ["/smc.js", [args.local ? "local.js" : "smc.js", "text/javascript; charset=utf-8"]],
]);

function reply(response, status, data, type = "application/json; charset=utf-8") {
    response.writeHead(status, {
        "Content-Type": type,
        "Cache-Control": "no-store",
        "Content-Security-Policy": "default-src 'self'; img-src 'self' data:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'",
        "X-Frame-Options": "DENY",
        "Permissions-Policy": "camera=(), microphone=(), geolocation=(), payment=()",
        "Cross-Origin-Opener-Policy": "same-origin",
        "X-Content-Type-Options": "nosniff",
        "Cross-Origin-Resource-Policy": "same-origin",
        "Referrer-Policy": "no-referrer",
    });
    response.end(type.startsWith("application/json") ? JSON.stringify(data) : data);
}

function authorized(request) {
    const header = request.headers.authorization ?? "";
    if (access) return header.startsWith("Bearer ") && access.authorized(header.slice(7));
    const expected = "Bearer " + secret;
    return header.length === expected.length
        && timingSafeEqual(Buffer.from(header, "latin1"), Buffer.from(expected));
}

const server = createServer(async (request, response) => {
    try {
        const authority = request.headers.host;
        const viaHttps = !!community && authority === community.host && request.headers["x-forwarded-host"] === authority
            && request.headers["x-forwarded-proto"] === "https" && request.headers["x-rusty-portal"] === "caddy";
        const origin = (viaHttps ? "https://" : "http://") + authority;
        if (!viaHttps && authority !== host && !(args.local && authority === "localhost:" + Number(args.port))) {
            return reply(response, 403, { error: "Invalid host" });
        }
        // Embedded browsers can omit Origin. Both HTTPS checkouts use one-use
        // tickets. Lamp XHR additionally requires a non-simple header and JSON.
        // Never accept a mismatched Origin or cross-site Fetch Metadata.
        const lampXHR = viaHttps && request.method === "POST" && request.url === "/community/lamp"
            && request.headers.origin === undefined && !request.headers["sec-fetch-site"]
            && request.headers["x-rusty-lamp"] === "1" && request.headers["content-type"] === "application/json";
        const nativeForm = viaHttps && request.method === "POST" && /^\/community\/game-shop\/[0-9a-f]{32}$/.test(request.url)
            && request.headers.origin === undefined && !request.headers["sec-fetch-site"];
        const publicHead = request.method === "HEAD"
            && ["/b", "/community/discord-privacy", "/community/discord-terms"].includes(request.url.split("?")[0]);
        if (!nativeForm && !lampXHR && (request.headers.origin !== undefined || (community && request.method !== "GET" && !publicHead))
            && request.headers.origin !== origin) {
            return reply(response, 403, { error: "Invalid origin" });
        }
        if (args.local && (request.socket.remoteAddress !== "127.0.0.1"
            || (!viaHttps && Object.keys(request.headers).some(name => name === "forwarded" || name.startsWith("x-forwarded-"))))) {
            return reply(response, 403, { error: "Open the console directly on this PC." });
        }
        let route = request.url;
        let websiteAdmin = false, operator = null;
        if (community) {
            if (await community.handle(request, response, viaHttps)) return;
            if (viaHttps && ["/api/local-session","/api/health","/operator"].includes(route))
                return reply(response,404,{error:"Not found"});
            if (route === "/operator" && !viaHttps) route = "/";
            else if (route !== "/api/health" && route !== "/api/local-session" && (route === "/admin" || viaHttps || !authorized(request) || request.headers.cookie)) {
                const session = await community.current(request,viaHttps);
                websiteAdmin = session?.admin === true;
                if (websiteAdmin) operator = session;
                if (route === "/admin") {
                    if (!websiteAdmin) return reply(response,403,{error:"Administrator sign-in required."});
                    route = "/";
                }
                if (viaHttps && !websiteAdmin) return reply(response,403,{error:"Administrator sign-in required."});
            }
        }
        if (request.method === "GET" && staticFiles.has(route)) {
            const [file, type] = staticFiles.get(route);
            return reply(response, 200, readFileSync(join(here, "ui", file)), type);
        }
        if (!route.startsWith("/api/")) return reply(response, 404, { error: "Not found" });
        if (args.local && request.method === "GET" && route === "/api/health") {
            return reply(response, 200, { service: "silkroad-local-smc", pid: process.pid });
        }
        if (args.local && request.method === "POST" && route === "/api/local-session") {
            if (request.headers.origin !== "http://" + authority
                || request.headers["sec-fetch-site"] !== "same-origin"
                || request.headers["x-silkroad-console"] !== "local") {
                return reply(response, 403, { error: "Open the local dashboard in a browser on this PC." });
            }
            const [status, result] = await access.login(await jsonBody(request, 4096));
            audit("portal-login", { status });
            if (status===200) await community?.history?.record(null,"Local console sign-in");
            return reply(response, status, result);
        }
        if (!websiteAdmin && !authorized(request)) return reply(response, 401, { error: args.local
            ? "Sign in to the server console." : "افتح رابط اللوحة من نافذة التشغيل." });
        if (args.local && request.method === "POST" && route === "/api/logout") {
            if (websiteAdmin) {
                await community.logout(request,response,viaHttps);
                await community.history.record(operator,"Admin sign-out");
            }
            else access.logout(request.headers.authorization.slice(7));
            return reply(response, 200, { ok: true });
        }
        if (args.local && request.method === "GET" && route === "/api/overview") {
            const current = await observedStatus();
            return reply(response, 200, { current, admin: true, agent: agent.state, schedule: schedule.view() });
        }
        if (health && route === "/api/server-health" && request.method === "GET") {
            return reply(response,200,{...await health(),economy:community?.economy?.()});
        }
        if (swarm && route === "/api/swarm") {
            if(request.method==="GET")return reply(response,200,swarm.view());
            if(request.method==="POST"){
                const body=await jsonBody(request,2048);
                const [code,result]=swarm.change(body);
                if(code===200){
                    audit("swarm-"+body.action,{...result.settings,revision:result.revision});
                    await community?.history?.record(operator,"Swarm "+body.action,result.settings.scenario+" · "+result.settings.players);
                }
                return reply(response,code,result);
            }
        }
        if (parity && route === "/api/parity") {
            if (request.method === "GET") return reply(response,200,parity.view());
            if (request.method === "PUT") {
                const body = await jsonBody(request,16384);
                const result = parity.save(body);
                audit("parity-review",{id:body.id,status:body.status,revision:body.revision});
                return reply(response,200,result);
            }
        }
        if (pvp && route === "/api/pvp") {
            if(request.method==="GET")return reply(response,200,pvp.view());
            if(request.method==="PUT"){
                const [code,result]=pvp.save(await jsonBody(request,8192));
                if(code===200){
                    audit("pvp-settings",{revision:result.revision,updates:result.updates});
                    await community?.history?.record(operator,"PvP schedule updated",result.updates.join(" · "));
                }
                return reply(response,code,result);
            }
        }
        if (seasons && route === "/api/seasons") {
            if(request.method==="GET")return reply(response,200,await seasons.view());
            if(request.method==="PUT"){
                const [code,result]=seasons.save(await jsonBody(request,16384));
                if(code===200){
                    audit("seasonal-settings",result);
                    await community?.history?.record(operator,"Seasonal events updated",Object.entries(result.carnival?{...result.events,carnival:result.carnival}:result.events)
                        .map(([key,row])=>key+" "+(row.enabled?new Date(row.start).toISOString()+" to "+new Date(row.end).toISOString():"off")).join(" · "));
                }
                return reply(response,code,result);
            }
        }
        if (schedule && route === "/api/schedule" && request.method === "PUT") {
            const body = await jsonBody(request);
            if (agent.restarting) return reply(response, 409, { error: "Restart already in progress." });
            const [code, result] = schedule.save(body);
            if (code < 300) await community?.history?.record(operator,"Restart schedule saved",
                result.enabled ? result.time+" · Sun=0 · "+result.days.join(",") : "Disabled");
            return reply(response, code, result);
        }
        if (agent && request.method === "POST" && ["/api/players", "/api/holdings", "/api/radar", "/api/map-tile", "/api/items", "/api/change", "/api/restart"].includes(route)) {
            const body = await jsonBody(request, AGENT_BODY_LIMIT);
            if (route === "/api/change") await community?.history?.prepare(operator,body);
            const [code, result] = await agent.call(route.slice(5), body, settings.revision);
            if (code===200 && route==="/api/holdings") await community?.history?.record(operator,"Inventory and storage inspection","#"+body.id);
            if (code===200 && route==="/api/players") await community?.history?.record(operator,"Player lookup");
            if (code < 300 && route === "/api/restart") await community?.history?.record(operator,"Agent restart requested");
            return reply(response, code, result);
        }
        if (sendNotice && request.method === "POST" && route === "/api/notice") {
            const [code, result] = await sendNotice(await jsonBody(request));
            if (code < 300) await community?.history?.record(operator,"Server notice sent");
            return reply(response, code, result);
        }
        if (request.method === "GET" && route === "/api/config") {
            return reply(response, 200, { fields, systems, observed, managed: managed && {
                name: managed.name, agent: managed.agent, gateway: managed.gateway, database: managed.database,
            }, settings });
        }
        if (request.method === "GET" && route === "/api/status") {
            const [current, controlled] = await Promise.all([observedStatus?.(), managedStatus?.()]);
            return reply(response, 200, {
                observed: current,
                managed: managed && {
                    ...controlled,
                    services: supervisor.snapshot(),
                    job: supervisor.job,
                    error: supervisor.error,
                    revision: settings.revision,
                },
            });
        }
        if (request.method === "GET" && route === "/api/logs") {
            return reply(response, 200, supervisor?.log ?? []);
        }
        if (!settingsDir) return reply(response, 409, { error: "لا يوجد ملف تشغيل مُدار." });
        if (request.method === "PUT" && route === "/api/settings") {
            const body = await jsonBody(request);
            if (agent?.restarting || supervisor?.job || body.revision !== settings.revision) {
                return reply(response, 409, { error: "Settings changed or a service is busy. Reload before saving." });
            }
            if (args.local && body.zones?.length !== 0) return reply(response, 400, { error: "Region changes require a managed profile." });
            const prior=settings.overrides;
            settings = writeSettings(validateSettings(body));
            for (const {key,label,default:base} of fields) {
                const before=prior[key]??base, after=settings.overrides[key]??base;
                if (before!==after) await community?.history?.record(operator,"Game settings saved",label+" · "+before+" → "+after);
            }
            audit("settings-saved", { revision: settings.revision });
            return reply(response, 200, settings);
        }
        if (supervisor && request.method === "POST" && route === "/api/action") {
            const { action, target } = await jsonBody(request);
            if (!["start", "stop", "restart"].includes(action) || !["stack", "agent", "gateway"].includes(target)) {
                return reply(response, 400, { error: "أمر غير صالح." });
            }
            if (supervisor.job) return reply(response, 409, { error: "يوجد أمر تشغيل قيد التنفيذ." });
            supervisor.dispatch(action, target, settings.revision);
            return reply(response, 202, { action, target });
        }
        return reply(response, 404, { error: "Not found" });
    } catch (error) {
        if (!response.headersSent && error instanceof RequestError) return reply(response, error.status, { error: error.message });
        if (!response.headersSent) reply(response, 400, { error: args.local ? "Check the submitted values." : error.message });
        else response.end();
    }
});
server.listen(Number(args.port), "127.0.0.1", () => {
    if (schedule) {
        schedule.tick();
        setInterval(schedule.tick, 2000).unref();
    }
    const url = args.local ? "http://localhost:" + Number(args.port) + "/" : "http://" + host + "/#" + secret;
    console.log(args.local ? "Silkroad SMC ready on " + url : url);
    if (args.open && process.platform === "win32") {
        const opener = spawn("rundll32.exe", ["url.dll,FileProtocolHandler", url], {
            stdio: "ignore", windowsHide: true,
        });
        opener.on("error", () => console.error("Open the URL shown above."));
        opener.unref();
    }
});
