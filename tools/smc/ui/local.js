const $ = id => document.getElementById(id);
const text = (id, value) => { $(id).textContent = value ?? "—"; };
// Strip obsolete shortcut URLs. Keep the signed-in session only in this tab's memory.
if (/^#[a-f0-9]{64}$/.test(location.hash)) history.replaceState(null, "", "/");
let key;
let admin = false;
let revision;
let dirty = false;
let restarting = false;
let saving = false;
let changing = false;
let current;
let remoteRestart = false;

async function api(path, method = "GET", value) {
    const headers = { "Content-Type": "application/json" };
    if (path === "local-session") headers["X-Silkroad-Console"] = "local";
    else if (key) headers.Authorization = "Bearer " + key;
    const res = await fetch("/api/" + path, {
        mode: "same-origin", referrerPolicy: "same-origin",
        method, headers, body: JSON.stringify(value), redirect: "error",
        signal: AbortSignal.timeout(path === "restart" ? 235000 : 35000),
    });
    if ((res.status === 401 || res.status === 403) && (key || location.pathname === "/admin")) location.replace("/");
    let result;
    try {
        result = await res.json();
    } catch (error) {
        if (error.name !== "SyntaxError") throw error;
        const hint = res.status === 404
            ? "Check the dashboard routes in the web proxy."
            : "Refresh the dashboard or check the website service.";
        throw new Error(`/api/${path} returned HTTP ${res.status} without valid JSON. ${hint}`);
    }
    if (!res.ok) throw new Error(result?.error || "Request failed.");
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

const minimumKey = "game.caravans.threshold";
function settingsStatus(message) {
    text("saveStatus", message);
    document.querySelector('.opsLinks a[href="#settings"]').classList.toggle("edited",dirty);
}
async function loadSettings() {
    const { settings, fields } = await api("config");
    revision = settings.revision;
    $("fields").replaceChildren();
    const tuning = $("fields");
    const trade = document.createElement("fieldset");
    trade.id = "tradeRates";
    const title = document.createElement("legend");
    title.textContent = "Legend VII · RustyRoad trade rates";
    trade.append(title);
    for (const f of fields) {
        if (f.key === minimumKey) {
            const input = $("consignmentMinimum");
            Object.assign(input, { name: f.key, min: f.min, max: f.max, step: f.step,
                defaultValue: f.default, value: settings.overrides[f.key] ?? f.default });
            const reset = $("resetMinimum");
            reset.textContent = "Use default (" + metric(f.default) + ")";
            reset.onclick = () => {
                input.value = input.defaultValue;
                input.dispatchEvent(new Event("input", { bubbles: true }));
            };
            $("consignment").hidden = false;
            continue;
        }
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
        if (f.key === "max-player-count") {
            input.placeholder = "Default " + metric(f.default);
            const hint = document.createElement("small");
            hint.textContent = "1 to " + metric(f.max) + ". " + f.description;
            label.append(hint);
        }
        if (f.key.startsWith("game.caravans.")) {
            input.placeholder = "Default " + f.default;
            trade.append(label);
        } else tuning.append(label);
    }
    if (trade.childElementCount > 1) {
        tuning.append(trade);
    }
}

$("tuning").oninput = () => {
    dirty = true;
    settingsStatus("Unsaved changes");
    updateControls();
};
$("tuning").onsubmit = async event => {
    event.preventDefault();
    if (!admin) return;
    const overrides = {};
    for (const [field, value] of new FormData($("tuning"))) {
        if (field === minimumKey && value === $("consignmentMinimum").defaultValue) continue;
        if (value !== "") overrides[field] = value === "true" || (value === "false" ? false : Number(value));
    }
    saving = true;
    updateControls();
    try {
        const result = await api("settings", "PUT", { revision, overrides, zones: [] });
        revision = result.revision;
        dirty = false;
        settingsStatus("Saved for the next agent start.");
    } catch (e) { settingsStatus(e.message); }
    finally { saving = false; updateControls(); }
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
$("login").onsubmit = async event => {
    event.preventDefault();
    if ($("signIn").disabled) return;
    $("signIn").disabled = true;
    text("loginError", "");
    try {
        const session = await api("local-session", "POST", {
            username: $("username").value, password: $("password").value,
        });
        key = session.key;
        text("role", session.username);
        $("loginPanel").hidden = true;
        $("logout").hidden = false;
        $("dashboard").hidden = false;
        refresh();
    } catch (error) {
        text("loginError", error.message);
        $("password").focus();
    } finally {
        $("password").value = "";
        $("signIn").disabled = false;
    }
};
$("logout").onclick = async () => {
    $("dashboard").hidden = true;
    $("logout").disabled = true;
    try { await api("logout", "POST"); }
    finally { location.replace("/"); }
};
window.addEventListener("pageshow", event => {
    if (event.persisted) location.reload();
});
async function connect() {
    try {
        await loadSettings();
        admin = true;
    } catch (error) {
        admin = false;
        text("access", error.message + " Retrying…");
    }
    controls();
    $("access").hidden = admin;
    $("tuning").hidden = !admin;
    if (!admin) text("playerAccess", $("access").textContent);
}
async function refresh() {
    if (!admin) await connect();
    // Polling must not reset edited fields or replay a notice after a restart.
    try {
        const result = await api("overview");
        current = result.current;
        remoteRestart = !!result.agent?.restarting;
        if (result.schedule) showSchedule(result.schedule);
        showStatus(current);
    } catch { current = null; showStatus(null); }
    updateControls();
    setTimeout(refresh, 5000);
}

let player;
let item;
let restartResult = "";
let scheduleRevision;
let editingSchedule = false;
let savingSchedule = false;
let scheduleBusy = false;
const weekdays = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const scheduleDays = [1,2,3,4,5,6,0].map(day => {
    const label = document.createElement("label");
    const input = document.createElement("input");
    Object.assign(input, { type: "checkbox", value: day });
    const span = document.createElement("span");
    span.textContent = weekdays[day];
    label.append(input, span);
    $("scheduleDays").append(label);
    return input;
});

function showSchedule(plan) {
    scheduleBusy = plan.busy;
    if (!editingSchedule && !savingSchedule) {
        scheduleRevision = plan.revision;
        $("scheduleEnabled").checked = plan.enabled;
        $("scheduleTime").value = plan.time;
        for (const day of scheduleDays) day.checked = plan.days.includes(Number(day.value));
    }
    const format = date => new Date(date).toLocaleString("en-US", {
        timeZone: plan.zone, weekday: "short", month: "short", day: "numeric", hour: "numeric", minute: "2-digit",
    });
    text("scheduleBadge", plan.fault ? "Paused" : plan.enabled ? "Enabled" : "Off");
    $("scheduleBadge").className = plan.fault ? "error" : plan.enabled ? "live" : "";
    text("scheduleNext", plan.fault ? "Paused" : plan.next ? format(plan.next) : "No restart scheduled");
    text("nextRestart", $("scheduleNext").textContent + (plan.next && !plan.fault ? " · " + plan.zone.replaceAll("_", " ") : ""));
    text("scheduleZone", plan.zone.replaceAll("_", " "));
    text("scheduleNotice", plan.warning ? plan.warning.minutes + " min warning " +
        (plan.warning.accepted ? "accepted" : plan.busy ? "pending" : "unconfirmed") : "The in-game countdown follows.");
    const results = { success: "Back online", missed: "Skipped · time missed", unwarned: "Skipped · final notice failed",
        blocked: "Skipped · check services", busy: "Skipped · console busy", running: "Restarting…",
        unconfirmed: "Check services and logs" };
    text("scheduleLast", results[plan.last?.status] || "No runs yet");
    text("scheduleDate", plan.last ? format(plan.last.at) : "");
    if (plan.fault) {
        text("scheduleMessage", plan.fault);
        editingSchedule = true;
    }
}

$("scheduleForm").oninput = () => {
    editingSchedule = true;
    text("scheduleMessage", "Unsaved schedule");
    updateControls();
};
$("scheduleForm").onsubmit = async event => {
    event.preventDefault();
    if ($("scheduleSave").disabled) return;
    const days = scheduleDays.filter(day => day.checked).map(day => Number(day.value));
    if (!days.length) return text("scheduleMessage", "Choose at least one day.");
    const enabled = $("scheduleEnabled").checked;
    const time = $("scheduleTime").value;
    const repeat = days.length === 7 ? "Every day" : days.map(day => weekdays[day]).join(", ");
    savingSchedule = true;
    updateControls();
    try {
        if (enabled && !await confirmChange("Enable scheduled restarts?",
            repeat + " at " + time + " (" + $("scheduleZone").textContent + ").\n\nPlayers will receive advance notices and be disconnected after the countdown. Times less than a minute away are skipped.",
            "Save schedule")) return;
        const saved = await api("schedule", "PUT", { revision: scheduleRevision, enabled, time, days });
        editingSchedule = savingSchedule = false;
        showSchedule(saved);
        text("scheduleMessage", enabled ? "Schedule saved" : "Automatic restarts off");
    } catch (e) { text("scheduleMessage", e.message); }
    finally { savingSchedule = false; updateControls(); }
};

function updateControls() {
    const rpc = current?.rpc;
    const busy = restarting || remoteRestart;
    $("scheduleCard").hidden = !admin || !scheduleRevision;
    $("scheduleForm").querySelectorAll("input").forEach(el => el.disabled = busy || savingSchedule);
    $("scheduleSave").disabled = !admin || busy || scheduleBusy || savingSchedule || !editingSchedule;
    const reason = busy ? "Restarting the game agent…" :
        !admin || !current?.agent || !current?.database || !rpc?.healthy || !rpc.accepting ? "Agent unavailable" :
        !Number.isSafeInteger(rpc.sessions) || rpc.sessions < 0 || rpc.sessions !== (rpc.offline_hunters ?? 0) ||
            rpc.reservations !== 0 ? "Waiting for players, stalls and logins to clear" :
        saving || changing ? "Saving changes…" : dirty ? "Save settings first" : "";
    $("restart").disabled = !!reason;
    text("restartHint", reason || restartResult || (rpc?.offline_hunters
        ? "Offline hunters will log out and save on restart" : "No active or pending logins"));
    $("tuning").querySelectorAll("input,select,button").forEach(el => el.disabled = busy || saving);
    $("players").hidden = !admin;
    $("playerAccess").hidden = admin;
    $("players").querySelectorAll("input,button,select").forEach(el => {
        el.disabled = busy || changing || el.dataset.boundary === "true";
    });
    if (player?.busy) {
        $("changeStats").disabled = true;
        $("give").disabled = true;
        $("saveGold").disabled = true;
    }
    if (player?.busy || !player?.pouch || player.pouch.blocked || player.pouch.boxes >= player.pouch.capacity) {
        for (const id of ["boxAmount", "addBoxes", "fillPouch"]) $(id).disabled = true;
    }
}
function confirmChange(title, detail, action) {
    const dialog = $("confirm");
    text("confirmTitle", title);
    text("confirmDetail", detail);
    text("confirmAction", action);
    dialog.returnValue = "";
    return new Promise(resolve => {
        dialog.onclose = () => resolve(dialog.returnValue === "apply");
        dialog.showModal();
    });
}
$("restart").onclick = async () => {
    const saved = revision;
    if (!await confirmChange("Restart the game agent?",
        "This applies your saved settings and logs out offline hunters. Connected players, stalls and pending logins block the restart. The gateway and database stay online.", "Restart agent")) return;
    if ($("restart").disabled) return;
    restarting = true;
    updateControls();
    try {
        await api("restart", "POST", { revision: saved });
        restartResult = "Agent restarted";
        settingsStatus("Agent restarted with the saved settings.");
    } catch (e) { restartResult = e.message; }
    finally { restarting = false; updateControls(); }
};
function feedback(value, error = false) {
    $("playerStatus").className = error ? "error" : "live";
    text("playerStatus", value);
}
function showPouch(p) {
    const bag = p.pouch;
    const free = bag ? Math.max(0, bag.capacity - bag.boxes) : 0;
    text("pouchCount", bag ? bag.boxes + " / " + bag.capacity : "Unavailable");
    $("pouchMeter").hidden = !bag?.capacity;
    $("pouchMeter").max = bag?.capacity || 1;
    $("pouchMeter").value = bag?.boxes || 0;
    text("pouchInfo", !bag ? "Pouch data unavailable. Search again after the game agent updates." :
        bag.blocked || (bag.slots + " slots · Room for " + free + " more · " +
            (p.busy ? "Saved count. Sign out and search again." : "Delivered to the trader pouch at next login.")));
    $("boxAmount").max = String(free);
    $("boxAmount").value = free && !bag.blocked ? "1" : "";
}
let snapshot = null, inspection = 0;
function clearHoldings() {
    inspection++;
    snapshot = null;
    $("holdings").open = false;
    $("heldFilter").value = $("heldLocation").value = "";
    $("heldItems").replaceChildren();
    $("heldHistory").replaceChildren();
    text("heldStatus", "");
}
function heldLine(title, detail) {
    const line = document.createElement("div");
    const name = document.createElement("strong");
    name.textContent = title;
    const sub = document.createElement("small");
    sub.textContent = detail;
    line.append(name, sub);
    return line;
}
function filterHeld() {
    if (!snapshot) return;
    const q = $("heldFilter").value.trim().toLowerCase();
    const location = $("heldLocation").value;
    const matches = snapshot.items.filter(i =>
        (!location || location === (i.chest ? "chest" : "bag")) &&
        (!q || String(i.id) === q || (i.name+" "+i.code).toLowerCase().includes(q)));
    text("heldStatus", matches.length+" of "+snapshot.items.length+" occupied slots");
    $("heldItems").replaceChildren(...matches.map(i => heldLine(
        i.name+(i.plus ? " +"+i.plus : "")+" × "+metric(i.count),
        (i.chest ? "Storage" : "Character")+" · Slot "+i.slot+" · #"+i.id+(i.name === i.code ? "" : " · "+i.code))));
}
async function inspectHeld() {
    const target = player, ticket = ++inspection;
    if (!target || !$("holdings").open) return;
    snapshot = null;
    $("heldItems").replaceChildren();
    $("heldHistory").replaceChildren();
    text("heldStatus","Loading saved items…");
    try {
        const result = await api("holdings","POST",{id:target.id});
        if (ticket !== inspection || target !== player) return;
        snapshot = result;
        filterHeld();
        const log = result.history.map(h => {
            const changes = [];
            if (h.item_id) changes.push("Item #"+h.item_id+" × "+h.quantity);
            for (const [key,label] of [["gold","Gold"],["level","Level"],["sp","SP"]]) {
                const a = h["old_"+key], b = h["new_"+key];
                if (a != null && b != null && a !== b) changes.push(label+" "+a+" → "+b);
            }
            return heldLine(changes.join(" · ") || "GM action", new Date(h.at).toLocaleString());
        });
        $("heldHistory").replaceChildren(...(log.length ? log : ["No GM changes recorded."]));
    } catch (e) {
        if (ticket === inspection && target === player) text("heldStatus",e.message);
    }
}
$("holdings").addEventListener("toggle", inspectHeld);
$("refreshHeld").addEventListener("click", inspectHeld);
$("heldFilter").addEventListener("input", filterHeld);
$("heldLocation").addEventListener("change", filterHeld);
function selectCharacter(p) {
    clearHoldings();
    player = p;
    item = null;
    $("emptyPlayer").hidden = true;
    $("editor").hidden = false;
    $("grant").hidden = true;
    $("itemResults").replaceChildren();
    $("itemPager").hidden = true;
    $("itemTerm").value = "";
    text("character", p.name + " · #" + p.id);
    text("presence", p.busy ? "Account busy · Sign out and search again" : "Offline");
    $("presence").className = p.busy ? "error" : "live";
    $("newLevel").value = p.level;
    $("newSp").value = p.sp;
    wallet(p);
    showPouch(p);
    $("itemSearch").reset();
    updateControls();
}
function selectItem(entry) {
    item = entry;
    $("grant").hidden = false;
    $("quantity").value = 1;
    $("quantity").focus({preventScroll:true});
    text("selectedItem", entry.name + " · #" + entry.id + " · " + entry.stack + " per slot");
}
function describe(p) {
    return "Lv. " + p.level + " · " + metric(p.sp) + " SP · " + (p.busy ? "Busy" : "Offline");
}
function lookup(prefix, select) {
    const characters = prefix === "player";
    const results = $(prefix + "Results");
    const prev = $(prefix + "Prev");
    const next = $(prefix + "Next");
    let offset = 0, term, generation = 0;
    let filters = {};
    async function run(page) {
        const attempt = ++generation;
        const target = player;
        offset = page;
        results.replaceChildren();
        $(prefix + "Pager").hidden = true;
        if (characters) {
            clearHoldings();
            player = null;
            $("editor").hidden = true;
            $("emptyPlayer").hidden = false;
        } else {
            item = null;
            $("grant").hidden = true;
        }
        feedback(characters ? "Searching characters…" : "Searching the item catalogue…");
        try {
            const data = await api(prefix + "s", "POST", { term, offset, ...filters });
            if (attempt !== generation || (!characters && player !== target)) return;
            const rows = characters ? data.players : data;
            if (characters) $("newLevel").max = data.cap;
            feedback(rows.length ? "" : "No matches. Try a name or ID.");
            for (const row of rows) {
                const button = document.createElement("button");
                button.type = "button";
                button.setAttribute("aria-pressed", "false");
                if (characters) button.dataset.character = row.id;
                else if (row.icon) {
                    const img = new Image(38, 38);
                    img.alt = "";
                    img.src = "data:image/png;base64," + row.icon;
                    button.append(img);
                } else {
                    const icon = document.createElement("strong");
                    icon.className = "fallback";
                    icon.textContent = "◇";
                    button.append(icon);
                }
                const info = document.createElement("div");
                info.textContent = row.name + " · #" + row.id;
                const detail = document.createElement("span");
                detail.textContent = characters ? describe(row) : row.code + (row.level ? " · Lv. " + row.level : "");
                info.append(detail);
                button.append(info);
                button.onclick = () => {
                    for (const sibling of results.children) sibling.setAttribute("aria-pressed", String(sibling === button));
                    feedback("");
                    select(row);
                };
                results.append(button);
            }
            results.scrollTop = 0;
            prev.dataset.boundary = String(offset === 0);
            next.dataset.boundary = String(rows.length < 18);
            $(prefix + "Pager").hidden = !offset && rows.length < 18;
            updateControls();
        } catch (e) {
            if (attempt === generation && (characters || target === player)) feedback(e.message, true);
        }
    }
    $(prefix + "Search").onsubmit = e => {
        e.preventDefault();
        term = $(prefix + "Term").value.trim();
        if (!characters) {
            term ||= "*";
            filters = { family: $("family").value, min_level: $("low").valueAsNumber || 0,
                max_level: $("high").value === "" ? null : $("high").valueAsNumber };
        }
        run(0);
    };
    prev.onclick = () => run(Math.max(0, offset - 18));
    next.onclick = () => run(offset + 18);
}
lookup("player", selectCharacter);
lookup("item", selectItem);
async function changePlayer(action, detail) {
    if (!player || player.busy || changing) return;
    const give = action.kind === "Give";
    const selected = player;
    const change = { id: player.id, revision: player.revision, request: crypto.randomUUID(), action };
    const specialty = action.kind === "Specialty";
    if (!await confirmChange(player.name + " · #" + player.id, detail, specialty ? "Add boxes" : give ? "Give item" : "Save changes")) return;
    if (player !== selected || player.revision !== change.revision || changing) return;
    changing = true;
    updateControls();
    feedback("Saving…");
    try {
        const saved = await api("change", "POST", change);
        if (player !== selected) return;
        Object.assign(player, saved);
        $("newLevel").value = saved.level;
        $("newSp").value = saved.sp;
        wallet(player);
        for (const button of $("playerResults").children) {
            if (button.dataset.character === String(saved.id)) button.querySelector("span").textContent = describe(player);
        }
        if (specialty) {
            showPouch(player);
            return feedback("Added " + action.quantity + " Specialty Goods Boxes to " + player.name + "’s trader pouch.");
        }
        if (give) $("grant").hidden = true;
        feedback(give ? "Delivered to " + player.name + " in bag slot(s) " + saved.slots.join(", ") + "." : "Saved changes for " + player.name + ".");
    } catch (e) {
        feedback(e.message, true);
        if (player !== selected) return;
        player.busy = true;
        text("presence", "Search again to refresh");
    } finally { changing = false; updateControls(); }
}
function reviewBoxes(fill) {
    const bag = player?.pouch;
    if (!bag || bag.blocked || player.busy || changing) return;
    const free = bag.capacity - bag.boxes;
    const quantity = fill ? free : $("boxAmount").valueAsNumber;
    if (!Number.isInteger(quantity) || quantity < 1 || quantity > free) return feedback("Choose an amount that fits in the trader pouch.", true);
    $("boxAmount").value = String(quantity);
    changePlayer({ kind: "Specialty", quantity, capacity: bag.capacity },
        "Add " + quantity + " Specialty Goods Boxes (#35024)?\nTrader pouch  " + bag.boxes + " → " + (bag.boxes + quantity) + " of " + bag.capacity);
}
$("fillPouch").onclick = () => reviewBoxes(true);
$("specialty").onsubmit = e => { e.preventDefault(); reviewBoxes(false); };
$("stats").onsubmit = e => {
    e.preventDefault();
    const level = Number($("newLevel").value);
    const sp = Number($("newSp").value);
    if (level === player.level && sp === player.sp) return feedback("No changes to save.");
    changePlayer({ kind: "Set", level, sp }, "Level  " + player.level + " → " + level + "\nSkill points  " +
        metric(player.sp) + " → " + metric(sp) + (level !== player.level ?
        "\n\nChanging level resets current level XP and adjusts Strength, Intelligence and free stat points." : ""));
};
$("grant").onsubmit = e => {
    e.preventDefault();
    const quantity = Number($("quantity").value);
    changePlayer({ kind: "Give", item: item.id, quantity }, "Give " + quantity + " × " + item.name + " (#" + item.id +
        ")?\n" + item.code + "\n\nRequires " + Math.ceil(quantity / item.stack) + " empty inventory slot(s).");
};

function wallet(p) {
    $("wallet").hidden = typeof p.gold !== "string";
    if (!$("wallet").hidden) text("balance", BigInt(p.gold).toLocaleString("en-US"));
    $("wallet").reset();
}
$("wallet").onsubmit = ev => {
    ev.preventDefault();
    const mode = $("operation").value;
    const raw = $("coins").value.trim();
    if (!/^(?:\d+|\d{1,3}(?:,\d{3})+)$/.test(raw)) return feedback("Enter a whole amount of gold.",true);
    const amount = BigInt(raw.replaceAll(",",""));
    const old = BigInt(player.gold);
    const next = mode === "Set" ? amount : mode === "Remove" ? old - amount : old + amount;
    if (next < 0n || next > 9223372036854775807n || next === old) return feedback("Choose a different balance within the gold limit.",true);
    changePlayer({kind:"Gold",mode,amount:String(amount)}, "Gold balance\n" + old.toLocaleString("en-US") + " → " + next.toLocaleString("en-US") + "\n\nChange  " + (next>old?"+":"") + (next-old).toLocaleString("en-US"));
};
$("presets").onclick = event => {
    const button = event.target.closest("button");
    if (!button) return;
    $("itemSearch").reset();
    if (button.textContent !== "Clear") $("itemTerm").value = button.textContent;
    $("itemSearch").requestSubmit();
};
let lookupTimer;
$("itemSearch").oninput = () => {
    clearTimeout(lookupTimer);
    $("grant").hidden = true;
    lookupTimer = setTimeout(() => {
        if (player && !changing && !$("itemTerm").disabled) $("itemSearch").requestSubmit();
    }, 330);
};
if (location.pathname === "/admin") {
    $("discordAdmin").hidden = $("communityTools").hidden = $("communityBack").hidden = $("staffForum").hidden = $("launcherNotices").hidden = $("silkAdmin").hidden = false;
    fetch("/community/me").then(r=>r.json()).then(v=>$("publishNews").hidden=!v.user?.publisher).catch(()=>{});
    $("mailSettings").hidden = location.protocol !== "http:";
    $("loginPanel").hidden = true;
    $("logout").hidden = false;
    $("dashboard").hidden = false;
    text("role", "Administrator");
    refresh();
}

// Seasonal controls use the existing authenticated admin session. Only a
// deliberate reload replaces edits while the live progress line refreshes.
{
    const panel=$("seasonsPage"),form=$("seasonForm");
    const titles={carnival:"Balloon Carnival",winter:"Freezing Winter",lucky:"Lucky Boxes",letters:"Event Letters"};
    let goalPerCharacter=1_000;
    const info={
        carnival:"Schedule one run. Jooa offers balloons during the last ten minutes of each active hour. When the event ends, new summons, giveaways, exchanges and Rubber Piece drops stop. Players can finish balloons already in play.",
        get winter(){return `Snow Slaves drop Snowflakes. Trade 10 at So-Ok to advance the gauge. Set a shared Snowflake goal in multiples of 10. Zero uses ${goalPerCharacter.toLocaleString("en-US")} per character, including offline characters, at the start of each round. Changing the goal keeps collected flakes. Lowering it can trigger rewards immediately. Everyone gets +20% EXP and skill EXP for one hour. Each goal earns a White Knight wave. After five clears, the Princess joins the Knights. Each boss winner gets one cleaning credit for a Dirty Lamp at So-Ok.`;},
        lucky:"Collect boxes from monsters and exchange them at So-Ok. Unspent event boxes expire at the scheduled end.",
        letters:"Collect one item per letter, including repeats. Use only T, H, A, N, K and S. Keep an empty bag slot for the prize."
    };
    let draft,draftNames,loading=false;
    const zone="America/Chicago";
    const central=new Intl.DateTimeFormat("en-US",{
        timeZone:zone,year:"numeric",month:"2-digit",day:"2-digit",hour:"2-digit",minute:"2-digit",hourCycle:"h23"
    });
    function localTime(ms){
        if(!ms)return "";
        const t=Object.fromEntries(central.formatToParts(ms).map(p=>[p.type,p.value]));
        return t.year+"-"+t.month+"-"+t.day+"T"+t.hour+":"+t.minute;
    }
    function serverInstant(value){
        if(!value)return 0;
        // Inspect both sides of the selected date for a daylight-saving transition.
        // Round-trip to reject skipped times and use the earlier occurrence of a repeated hour.
        const wall=Date.parse(value+"Z");
        if(!Number.isFinite(wall))return NaN;
        for(const probe of [wall-86400000,wall+86400000]){
            const instant=wall+probe-Date.parse(localTime(probe)+"Z");
            if(localTime(instant)===value)return instant;
        }
        return NaN;
    }
    function progress(data){
        const r=data.report;
        const state=!r?"Agent report unavailable":r.error?"Agent rejected the schedule. Check the server log.":
            r.revision!==data.revision?"Waiting for the game agent":r.active.length?"Live · "+r.active.map(k=>titles[k]).join(", "):"No seasonal events running";
        text("seasonState",state+(r?.active?.includes("winter")?" · "+metric(r.flakes)+" / "+metric(r.goal)+" flakes · "+r.clears+" clears · "+r.bosses+" bosses left"+(r.until>Date.now()?" · Boost ends "+new Date(r.until).toLocaleString(undefined,{timeZone:zone,timeZoneName:"short"}):""):"")+
            (draft && data.revision!==draft.revision?" · Another admin saved changes. Reload before editing.":""));
    }
    let chosen,edited=false;
    function markEdits(value){
        edited=value;
        text("seasonEdits",value?"Unsaved changes":"");
        document.querySelector('.opsLinks a[href="#seasons"]').classList.toggle("edited",value);
    }
    form.oninput=()=>markEdits(true);
    function choose(key) {
        chosen=key;
        for(const card of $("seasonCards").children)card.hidden=card.dataset.event!==key;
        for(const tab of $("seasonPicker").children)tab.setAttribute("aria-pressed",String(tab.dataset.event===key));
    }
    // All schedules save together. Expose the first invalid field before validation focuses it.
    form.addEventListener("invalid",event=>{
        if(event.target!==form.querySelector("input:invalid"))return;
        const box=event.target.closest("[data-event]");
        if(box)choose(box.dataset.event);
        const details=event.target.closest("details");
        if(details)details.open=true;
    },true);
    function draw(data){
        const {names,report,...plan}=data;
        goalPerCharacter=report?.goalPerCharacter ?? goalPerCharacter;
        draft=plan;
        draftNames=names;
        const cards=$("seasonCards");
        cards.replaceChildren();
        $("seasonPicker").replaceChildren();
        for(const [key,title] of Object.entries(titles)){
            const carnival=key==="carnival";
            const row=carnival?(draft.carnival??{enabled:false,start:0,end:0}):draft.events[key];
            const box=document.createElement("fieldset");
            box.innerHTML='<legend></legend><label class="seasonEnabled"><input type="checkbox"> Enable during schedule</label><p></p><div class="seasonFields"></div><details class="prizeWeights"><summary>Prize weights &amp; odds</summary></details>';
            box.dataset.event=key;
            const tab=document.createElement("button");
            tab.type="button";
            tab.textContent=title;
            tab.dataset.event=key;
            tab.onclick=()=>choose(key);
            $("seasonPicker").append(tab);
            box.querySelector("legend").textContent=title;
            const help=document.createElement("details");
            const how=document.createElement("summary");
            how.textContent="How this event works";
            const description=box.querySelector("p");
            description.textContent=info[key];
            description.before(help);
            help.append(how,description);
            const toggle=box.querySelector("input");
            toggle.checked=row.enabled;
            toggle.onchange=()=>{row.enabled=toggle.checked;for(const i of box.querySelectorAll("[type=datetime-local]"))i.required=toggle.checked};
            function field(label,obj,name,min,max,step=1){
                const el=document.createElement("label"),input=document.createElement("input");
                el.textContent=label;
                if(min==="date"){
                    input.type="datetime-local"; input.value=localTime(obj[name]); input.required=row.enabled;
                    input.oninput=()=>{
                        obj[name]=serverInstant(input.value);
                        input.setCustomValidity(Number.isFinite(obj[name])?"":"Choose a valid Chicago time. The clock skips an hour in spring.");
                    };
                }else if(min==="word"){
                    input.required=true;input.maxLength=12;input.pattern="[THANKS]{1,12}";input.value=obj[name];
                    input.oninput=()=>obj[name]=input.value=input.value.toUpperCase();
                }else{
                    Object.assign(input,{type:"number",required:true,min,max,step,value:obj[name]});
                    input.oninput=()=>obj[name]=input.valueAsNumber;
                }
                el.append(input);box.querySelector(".seasonFields").append(el);
            }
            field("Starts",row,"start","date");field("Ends",row,"end","date");
            if(carnival){
                box.querySelector(".prizeWeights").remove();
                if(!draft.carnival){
                    const hint=document.createElement("label"),manual=document.createElement("input");
                    manual.type="checkbox";
                    hint.className="seasonEnabled";
                    hint.append(manual," Replace the existing server schedule");
                    box.insertBefore(hint,box.querySelector(".seasonEnabled"));
                    const manage=()=>{
                        draft.carnival=manual.checked?row:null;
                        for(const input of box.querySelectorAll("input"))if(input!==manual)input.disabled=!manual.checked;
                    };
                    manual.onchange=manage;
                    manage();
                }
                cards.append(box);
                continue;
            }
            field(key==="winter"?"Snowflake drop %":"Drop per kill %",row,"chance",0.000001,100,"any");
            field("Max level gap · 0 for any",row,"gap",0,140);
            if(key==="winter"){
                const w=draft.winter;
                field("Boss level · 110 to 140",w,"level",110,140,10);
                field("Spawn interval in seconds",w,"interval",10,3600);
                field("Snow Slave limit",w,"cap",1,500);
                field("Snowflake goal · 0 for auto",w,"snowflakeGoal",0,2147483640,10);
                const warning=document.createElement("p");
                warning.textContent="Use multiples of 10. Lowering the goal can trigger rewards immediately.";
                box.querySelector(".seasonFields").after(warning);
            }
            if(key==="letters")field("Word to collect",draft,"word","word");
            if(key==="lucky")field("Boxes per roll",draft,"boxes",1,10);
            const odds=[];
            function update(){
                const total=Object.values(row.weights).reduce((a,b)=>a+b,0);
                for(const [id,out] of odds)out.value=total?(100*row.weights[id]/total).toFixed(2)+"%":"—";
            }
            for(const [id,value] of Object.entries(row.weights)){
                const el=document.createElement("label"),input=document.createElement("input"),out=document.createElement("output");
                el.className="seasonPrize";
                el.textContent=names[id];
                Object.assign(input,{type:"number",min:0,max:10000,required:true,value});
                input.oninput=()=>{row.weights[id]=input.valueAsNumber;update()};
                odds.push([id,out]);el.append(input,out);box.querySelector(".prizeWeights").append(el);
            }
            update();cards.append(box);
        }
        choose(chosen || report?.active?.find(key=>Object.hasOwn(titles,key)) || "carnival");
        markEdits(false);
        progress(data);form.hidden=false;
    }
    async function load(reset){
        if(loading || panel.hidden || !admin || $("dashboard").hidden)return;
        loading=true;
        try{
            const data=await api("seasons");
            if(reset||!draft)draw(data);else progress(data);
        }catch(error){text("seasonState",error.message)}
        finally{loading=false}
    }
    const observe=new MutationObserver(()=>load(false));
    for(const el of [panel,$("tuning")])observe.observe(el,{attributes:true,attributeFilter:["hidden"]});
    $("reloadSeasons").onclick=()=>{
        if(!edited || confirm("Discard unsaved seasonal changes?"))load(true);
    };
    setInterval(()=>load(false),15000);
    form.onsubmit=async event=>{
        event.preventDefault();
        if(!confirm("Save all seasonal schedules and reward odds? Active changes apply to the entire server. Unspent Lucky Boxes expire at the end of their event."))return;
        const button=form.querySelector("[type=submit]");button.disabled=true;
        try{
            const saved=await api("seasons","PUT",draft);
            draft.revision=saved.revision;
            markEdits(false);
            if(saved.carnival)draw({...saved,names:draftNames,report:null});
            text("seasonResult","Schedule saved. Check the agent status above for activation.");
            await load(false);
        }catch(error){text("seasonResult",error.message)}
        finally{button.disabled=false}
    };
}

// The private map is sampled only while open. Never reuse a previous sector's image.
{
    const panel = $("radar"), sectors = $("radarSector"), image = $("radarLand"), canvas = $("radarPoints");
    const colors = ["#70eddd","#ff9180","#ffca58"];
    const active = () => admin && panel.open && !$("playersPage").hidden && !document.hidden;
    let frame, dots = [], timer, generation = 0, tile;
    function draw() {
        const c = canvas.getContext("2d");
        c.clearRect(0,0,640,640);
        text("radarHover","");
        const kind = $("radarKind").value, query = $("radarFilter").value.toLowerCase().trim();
        dots = (frame?.points || []).filter(([,,k,name,id]) =>
            (!kind || +kind === k) && (!query || name.toLowerCase().includes(query) || String(id) === query));
        const counts = new Map();
        for (const [x,z,k,name,id] of dots) {
            const title = name + (id ? " · #"+id : "");
            counts.set(title, (counts.get(title) || 0)+1);
            c.beginPath();
            c.fillStyle = colors[k];
            c.strokeStyle = "#17120b";
            const u=x/3, v=640-z/3;
            if (k===2) {
                c.moveTo(u,v-8); c.lineTo(u+7,v); c.lineTo(u,v+8); c.lineTo(u-7,v); c.closePath();
            } else c.arc(u,v,k===0?6:3,0,2*Math.PI);
            c.fill();
            c.stroke();
        }
        $("radarList").replaceChildren(...[...counts].slice(0,200).map(([name,n])=>heldLine(name,n+" present")));
        if(frame && !frame.sectors.length) text("radarStatus","No outdoor markers yet. Showing Jangan until an active sector appears.");
        else if(frame) text("radarStatus", dots.length+" shown · "+frame.age+"s old"+(frame.points.length===4096?" · First 4,096 shown":""));
    }
    async function refreshMap() {
        clearTimeout(timer);
        timer=undefined;
        const ticket = ++generation;
        if(!active()) {
            frame = tile = undefined;
            image.hidden=true;
            sectors.replaceChildren();
            draw();
            text("radarStatus","");
            return;
        }
        const region = +sectors.value;
        try {
            const data=await api("radar","POST",{region});
            if(ticket!==generation || !active())return;
            if(data.waiting) {
                frame=undefined;
                draw();
                text("radarStatus","Waiting for a fresh world sample…");
                return;
            }
            if(!data.sectors.length) {
                sectors.replaceChildren(new Option("Jangan · #25000 · 0 / 0 / 0","25000"));
            } else if(document.activeElement!==sectors || !sectors.length || !data.sectors.some(([id])=>id===region)) {
                const list=data.sectors.sort((a,b)=>b[1][0]-a[1][0]||b[1][2]-a[1][2]||a[0]-b[0]);
                sectors.replaceChildren(...list.map(([id,nums])=>new Option("#"+id+" · "+nums.join(" / "),String(id),false,id===region)));
            }
            if(+sectors.value!==region) {
                frame=tile=undefined;
                image.hidden=true;
                draw();
                timer=setTimeout(refreshMap,0);
                return;
            }
            frame=data;
            draw();
            if(region && tile!==region) {
                image.hidden=true;
                const {png}=await api("map-tile","POST",{region});
                if(ticket!==generation || !active())return;
                tile=region;
                if(png) {
                    image.src="data:image/png;base64,"+png;
                    image.hidden=false;
                }
            }
        } catch(e) {
            if(ticket!==generation)return;
            frame=undefined;
            draw();
            text("radarStatus",e.message);
        } finally {
            if(ticket===generation && active() && !timer)timer=setTimeout(refreshMap,5000);
        }
    }
    function update() {clearTimeout(timer);timer=undefined;refreshMap();}
    canvas.addEventListener("pointermove",event=>{
        const rect=canvas.getBoundingClientRect();
        let nearest=14, label="";
        for (const [x,z,,name] of dots) {
            const d=Math.hypot(x/3-event.offsetX*640/rect.width,640-z/3-event.offsetY*640/rect.height);
            if(d<nearest){nearest=d;label=name+" · Sector X "+x+" / Z "+z;}
        }
        text("radarHover",label);
    });
    sectors.addEventListener("change",()=>{frame=tile=undefined;image.hidden=true;draw();update()});
    $("radarKind").addEventListener("change",draw);
    $("radarFilter").addEventListener("input",draw);
    panel.addEventListener("toggle",update);
    document.addEventListener("visibilitychange",()=>{if(panel.open)update()});
    new MutationObserver(()=>{if(panel.open)update()}).observe($("playersPage"),{attributes:true,attributeFilter:["hidden"]});
}
