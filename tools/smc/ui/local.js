const $ = id => document.getElementById(id);
const text = (id, value) => { $(id).textContent = value ?? "—"; };
// Strip obsolete shortcut URLs. Keep the new, per-run key only in memory.
if (/^#[a-f0-9]{64}$/.test(location.hash)) history.replaceState(null, "", "/");
let key;
let admin = false;
let revision;

async function api(path, method = "GET", value) {
    const headers = { "Content-Type": "application/json" };
    if (path === "local-session") headers["X-Silkroad-Console"] = "local";
    else if (key) headers.Authorization = "Bearer " + key;
    const res = await fetch("/api/" + path, {
        mode: "same-origin", referrerPolicy: "same-origin",
        method, headers, body: JSON.stringify(value), redirect: "error", signal: AbortSignal.timeout(9000),
    });
    if (res.status === 401) key = null;
    const result = await res.json();
    if (!res.ok) throw new Error(result.error || "Request failed.");
    return result;
}

function metric(value) {
    return Number.isFinite(value) ? value.toLocaleString("en-US") : "—";
}
function showStatus(status) {
    const rpc = status?.rpc;
    const world = rpc?.world;
    const healthy = rpc?.healthy && rpc.accepting && status?.gateway && status?.agent && status?.database;
    text("health", !status ? "Connection lost. Retrying…" : healthy ? "Online and accepting players" : "Check service availability");
    $("health").className = healthy ? "live" : "error";
    text("online", metric(rpc?.sessions));
    text("pending", metric(rpc?.reservations));
    text("regions", metric(world?.loaded_regions));
    text("level", metric(world?.max_level));
    for (const [id, label, rate] of [["xp","XP",world?.exp_rate], ["sp","SP",world?.sp_rate], ["loot","Loot",world?.loot_rate]]) {
        text(id, label + "  " + (rate == null ? "—" : rate + "×"));
    }
    $("list").replaceChildren();
    for (const [id, label] of [["gateway","Login gateway"],["agent","Game agent"],["database","PostgreSQL"]]) {
        const li = document.createElement("li");
        const state = document.createElement("span");
        state.textContent = status?.[id] ? "Online" : status ? "Offline" : "Unknown";
        state.className = status?.[id] ? "live" : "error";
        li.append(label, state);
        $("list").append(li);
    }
    text("time", status ? new Date(status.checked).toLocaleTimeString() : "Disconnected");
}

async function loadSettings() {
    const { settings, fields } = await api("config");
    revision = settings.revision;
    $("fields").replaceChildren();
    for (const f of fields) {
        const label = document.createElement("label");
        label.textContent = f.label;
        const input = document.createElement(f.boolean ? "select" : "input");
        input.name = f.key;
        if (f.boolean) {
            input.add(new Option("Server default", ""));
            input.add(new Option("Enabled", "true"));
            input.add(new Option("Disabled", "false"));
        } else {
            Object.assign(input, { type: "number", min: f.min, max: f.max, step: f.step, placeholder: "Server default" });
        }
        input.value = settings.overrides[f.key] ?? "";
        label.append(input);
        $("fields").append(label);
    }
}

$("tuning").onsubmit = async event => {
    event.preventDefault();
    if (!admin) return;
    const overrides = {};
    for (const [field, value] of new FormData($("tuning"))) {
        if (value !== "") overrides[field] = value === "true" || (value === "false" ? false : Number(value));
    }
    const button = $("tuning").querySelector("button");
    button.disabled = true;
    try {
        const result = await api("settings", "PUT", { revision, overrides, zones: [] });
        revision = result.revision;
        text("saveStatus", "Saved for the next agent start.");
    } catch (e) { text("saveStatus", e.message); }
    finally { button.disabled = false; }
};
let review = null;
let sending = false;
const message = $("message");
function controls() {
    const bytes = new TextEncoder().encode(message.value.trim()).length;
    const valid = bytes > 0 && bytes <= 240 && !/[\p{Cc}\p{Cs}\u2028\u2029]/u.test(message.value);
    text("count", bytes + " / 240 bytes");
    text("hint", !admin ? "Waiting for the local console…" : review ? "Send this to everyone online?"
        : !valid && bytes ? "Use one line of up to 240 bytes." : "Visible for 7 seconds and saved in chat.");
    $("count").className = bytes > 240 ? "error" : "";
    message.disabled = !admin || sending;
    message.hidden = review !== null;
    $("preview").hidden = !review;
    text("preview", review ? review.message : "");
    $("edit").hidden = !review || sending;
    text("send", sending ? "Sending…" : review ? "Send to everyone" : "Review notice");
    $("send").disabled = sending || !valid || !admin;
}
message.oninput = () => { text("result", ""); controls(); };
$("edit").onclick = () => { review = null; controls(); message.focus(); };
$("composer").onsubmit = async event => {
    event.preventDefault();
    if (sending || $("send").disabled) return;
    if (!review) {
        review = { id: crypto.randomUUID(), message: message.value.trim() };
        text("result", "");
        controls();
        return;
    }
    sending = true;
    controls();
    try {
        const ack = await api("notice", "POST", review);
        text("result", "Broadcast accepted by the shard at " + new Date().toLocaleTimeString() + ".");
        $("result").className = "live";
        message.value = "";
    } catch (e) {
        $("result").className = "error";
        text("result", e.name === "Error" ? e.message : "Delivery unknown. Check the server before resending.");
    } finally {
        sending = false;
        review = null;
        controls();
    }
};
async function connect() {
    try {
        if (!key) key = (await api("local-session", "POST")).key;
        if (!revision) await loadSettings();
        admin = true;
    } catch (error) {
        admin = false;
        text("access", error.message + " Retrying…");
    }
    controls();
    text("role", admin ? "Administrator" : "Connecting");
    $("access").hidden = admin;
    $("tuning").hidden = !admin;
}
async function refresh() {
    if (!admin || !key) await connect();
    // Polling must not reset edited fields or replay a notice after a restart.
    try {
        const result = await api("overview");
        showStatus(result.current);
        if (!result.admin && key) {
            key = null;
            await connect();
        }
    } catch { showStatus(null); }
    setTimeout(refresh, 5000);
}
refresh();
