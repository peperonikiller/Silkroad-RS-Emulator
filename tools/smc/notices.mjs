import { readFileSync } from "node:fs";

// Read only simple quoted top-level fields from the existing local shard file.
// Never accept an admin URL, headers or credentials from the browser.
function credentials(file) {
    const root = readFileSync(file, "utf8").replace(/^\uFEFF/, "").split(/^\s*\[/m, 1)[0];
    const field = key => {
        const match = root.match(new RegExp('^\\s*' + key + '\\s*=\\s*("[^"\\r\\n]*")\\s*(?:#.*)?$', "m"));
        return match && JSON.parse(match[1]);
    };
    const token = field("admin_token");
    if (field("admin_listen_addr") !== "127.0.0.1:15900" || !token || /[\r\n]/.test(token)) {
        throw new Error("Check the local shard configuration.");
    }
    return token;
}

export function shardAdmin(file, request = fetch) {
    const headers = { Authorization: "Bearer " + credentials(file), "Content-Type": "application/json" };
    return async (path, options) => {
        const res = await request("http://127.0.0.1:15900/admin/" + path, {
            ...options, headers, redirect: "error", signal: AbortSignal.timeout(3200),
        });
        if (!res.ok) throw new Error("Shard rejected request.");
        return res.json();
    };
}

export function noticeSender(file, audit, request = fetch) {
    const used = new Set();
    let busy = false;
    let last = 0;
    return async body => {
        const { message, id } = body ?? {};
        const error = (status, message) => [status, { error: message }];
        if (typeof message !== "string" || !message.trim() || Buffer.byteLength(message.trim()) > 240
            || /[\p{Cc}\p{Cs}\u2028\u2029]/u.test(message) || typeof id !== "string"
            || !/^[0-9a-f-]{36}$/i.test(id)) {
            return error(400, "Use a single line of up to 240 UTF-8 bytes.");
        }
        if (used.has(id)) return error(409, "This request was already submitted.");
        if (busy || Date.now() - last < 3000) return error(429, "Please wait a few seconds between notices.");
        busy = true;
        let submitted = false;
        try {
            const call = shardAdmin(file, request);
            const cluster = await call("cluster/status", { method: "GET" });
            if (!cluster.nodes.some(node => node.node_kind === "Agent")) {
                return error(503, "The game agent is offline. Nothing was sent.");
            }
            used.add(id);
            if (used.size > 256) used.delete(used.values().next().value);
            last = Date.now();
            submitted = true;
            const text = message.trim();
            const result = await call("notice", { method: "POST", body: JSON.stringify({ message: text }) });
            if (result.ok !== true || !Number.isInteger(result.notified_nodes) || result.notified_nodes < 1) {
                throw new Error("No nodes acknowledged.");
            }
            audit("notice-accepted", { id, bytes: Buffer.byteLength(text), nodes: result.notified_nodes });
            return [200, { ok: true, nodes: result.notified_nodes }];
        } catch {
            audit("notice-error", { id, submitted });
            return error(502, submitted ? "Delivery is uncertain. Check the agent log before sending again."
                : "Could not reach the local shard admin service. Nothing was sent.");
        } finally { busy = false; }
    };
}
