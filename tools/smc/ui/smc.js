const byId = (id) => document.getElementById(id);
const token = location.hash.slice(1) || sessionStorage.getItem("smc-token");
window.addEventListener("hashchange", () => {
    if (location.hash) location.reload();
});
if (location.hash) {
    sessionStorage.setItem("smc-token", token);
    history.replaceState(null, "", "/");
}

let config;
let view = "overview";
let profile = null;
let status;
let lastError;

function el(tag, text = "", className = "") {
    const element = document.createElement(tag);
    element.textContent = text;
    element.className = className;
    return element;
}

async function api(path, method = "GET", body) {
    const response = await fetch("/api/" + path, {
        method,
        headers: { Authorization: "Bearer " + token, "Content-Type": "application/json" },
        body: body === undefined ? undefined : JSON.stringify(body),
    });
    const data = await response.json();
    if (!response.ok) throw new Error(data.error);
    return data;
}

function feedback(message, error = false) {
    const box = byId("feedback");
    box.textContent = message;
    box.classList.toggle("error", error);
    box.hidden = !message;
}

function badge(label, tone = "") {
    return el("span", label, "tag " + tone);
}

const phaseLabels = {
    stopped: ["متوقف", ""], failed: ["خطأ", "alert"], running: ["يعمل", "live"],
    starting: ["جارٍ التشغيل", "pending"], stopping: ["إنهاء الجلسات والحفظ", "pending"],
};

const actionLabels = { start: "تشغيل", stop: "إيقاف", restart: "إعادة تشغيل" };
const managed = () => profile === "managed";

function showPage(next) {
    view = next;
    for (const page of document.querySelectorAll(".page")) page.hidden = page.id !== view;
    for (const button of document.querySelectorAll("nav button")) {
        if (button.dataset.view === view) button.setAttribute("aria-current", "page");
        else button.removeAttribute("aria-current");
    }
    if (view === "logs") refreshLogs();
    if (view === "systems") renderSystems();
    if (view === "overview") renderOverview();
}

async function action(action, target) {
    try {
        await api("action", "POST", { action, target });
        feedback("تم إرسال الأمر.");
        await refreshStatus();
    } catch (error) {
        feedback(error.message, true);
    }
}

function actionButtons(target, state) {
    const services = target === "stack" ? Object.values(state.services) : [state.services[target]];
    const active = services.some((service) => service.pid);
    const running = services.every((service) => service.phase === "running");
    return Object.entries(actionLabels).map(([command, label]) => {
        const button = el("button", target === "stack" && command === "start" ? "تشغيل السيرفر" : label,
            target === "stack" && command === "start" ? "primary" : "");
        button.type = "button";
        button.disabled = Boolean(state.job) || (command === "start" ? running : !active);
        if (target === "agent" && command !== "start" && state.services.gateway.pid) button.disabled = true;
        if (target === "gateway" && command === "start" && state.services.agent.phase !== "running") button.disabled = true;
        button.onclick = () => action(command, target);
        return button;
    });
}

function renderOverview() {
    if (!config) return;
    const current = status?.[profile];
    if (!current) {
        byId("checked").textContent = config[profile] ? "جارٍ فحص الخدمات" : "لا توجد بيئة سيرفر معرّفة.";
        return;
    }
    const endpoints = config[profile];
    byId("checked").textContent = "آخر فحص " + new Date(current.checked).toLocaleTimeString("ar-EG");
    const serviceNames = { gateway: "Gateway", agent: "Agent", database: "PostgreSQL" };
    const metrics = [
        ["منافذ الخدمات المتاحة", Object.keys(serviceNames).filter((name) => current[name]).length + " / 3"],
        ["جلسات Agent", current.rpc?.sessions ?? "—"],
        ["مستوى الإشغال", current.rpc?.population ?? "—"],
        ["مناطق NavMesh المحمّلة", current.rpc?.world?.loaded_regions ?? "—"],
    ].map(([label, value]) => {
        const card = el("div", "", "metric");
        card.append(el("span", label), el("strong", value));
        return card;
    });
    byId("metrics").replaceChildren(...metrics);

    const rows = Object.entries(serviceNames).map(([key, name]) => {
        const row = el("tr");
        const service = current.services?.[key];
        const endpoint = endpoints[key];
        const address = el("td", endpoint.host + ":" + endpoint.port, "mono");
        address.dir = "ltr";
        const state = el("td");
        let phase = service?.phase;
        if (phase === "running" && (!current[key] || (key === "agent" && !current.rpc?.healthy))) {
            state.append(badge("العملية تعمل · الفحص غير جاهز", "pending"));
        } else if (phase && (phase !== "stopped" || !current[key])) {
            state.append(badge(...phaseLabels[phase]));
        } else {
            state.append(current[key] ? badge("المنفذ متاح", "live") : badge("المنفذ لا يستجيب", "alert"));
        }
        const controls = el("td");
        if (service) {
            const buttons = el("div", "", "actions");
            buttons.append(...actionButtons(key, current));
            controls.append(buttons);
        } else {
            controls.textContent = "مراقبة";
        }
        row.append(el("td", name), address, state, el("td", service?.pid ?? current.pids?.[key] ?? "—", "mono"), controls);
        return row;
    });
    byId("service-rows").replaceChildren(...rows);
    byId("stack-actions").hidden = !managed();
    if (managed()) byId("stack-actions").replaceChildren(...actionButtons("stack", current));
    const pending = current.services?.agent.phase === "running"
        && current.services.agent.appliedRevision !== current.revision;
    byId("operation").textContent = current.job
        ? actionLabels[current.job.action] + " · " + current.job.target
        : pending ? "تعديلات محفوظة تنتظر إعادة تشغيل Agent" : "";

    const world = current.rpc?.world;
    const details = [
        ["RPC", current.rpc ? "يستجيب" : "غير متاح"],
        ["استقبال جلسات", current.rpc ? (current.rpc.accepting ? "مفتوح" : "مغلق") : "—"],
        ["حجوزات الدخول", current.rpc?.reservations ?? "—"],
        ["Max Level", world?.max_level ?? "—"],
        ["EXP / SP / Loot", world ? [world.exp_rate, world.sp_rate, world.loot_rate].map((rate) => rate + "×").join(" / ") : "—"],
        ["المناطق المغلقة", world?.disabled_regions ?? "—"],
        ["Scheduled Uniques", world ? (world.unique_spawns ? "مفعّل" : "متوقف") : "—"],
    ];
    byId("agent-details").replaceChildren(...details.map(([name, value]) => {
        const detail = el("div");
        detail.append(el("dt", name), el("dd", value));
        return detail;
    }));
    if (current.error && current.error !== lastError) feedback(current.error, true);
    lastError = current.error;
}

function renderField(field) {
    const card = el("div", "", "field");
    const input = field.boolean ? el("select") : el("input");
    input.id = "setting-" + field.key;
    input.dataset.setting = field.key;
    input.disabled = !managed();
    const value = config.settings?.overrides[field.key];
    if (field.boolean) {
        for (const [key, label] of [["", "استخدام إعداد السيرفر"], ["true", "تشغيل"], ["false", "إيقاف"]]) {
            input.add(new Option(label, key));
        }
    } else {
        input.type = "number";
        input.min = field.min;
        input.max = field.max;
        input.step = field.step;
        input.placeholder = String(field.default);
    }
    input.value = value ?? "";
    const label = el("label", field.label);
    label.htmlFor = input.id;
    card.append(label, el("p", field.description), input, el("small",
        field.boolean ? "الافتراضي المرفق · تشغيل" : "الافتراضي المرفق · " + field.default));
    return card;
}

function zoneRow(zone = { name: "", regions: [], closed: false }) {
    const row = el("div", "", "zone");
    const name = el("input");
    name.dataset.zone = "name";
    name.value = zone.name;
    name.required = true;
    name.maxLength = 60;
    name.placeholder = "مثال · المدينة الغربية";
    const ids = el("input");
    ids.dataset.zone = "regions";
    ids.dir = "ltr";
    ids.required = true;
    ids.placeholder = "25000, 0x61a9";
    ids.value = zone.regions.join(", ");
    const closed = el("select");
    closed.dataset.zone = "closed";
    closed.add(new Option("مفتوحة", "false"));
    closed.add(new Option("مغلقة", "true"));
    closed.value = String(zone.closed);
    const remove = el("button", "حذف");
    remove.type = "button";
    remove.onclick = () => {
        row.remove();
        if (!byId("zone-rows").children.length) showEmptyZones();
    };
    for (const [label, input] of [["اسم المجموعة", name], ["Region IDs", ids], ["الحالة", closed]]) {
        const wrapper = el("label", label);
        input.disabled = !managed();
        wrapper.append(input);
        row.append(wrapper);
    }
    remove.disabled = !managed();
    row.append(remove);
    return row;
}

function showEmptyZones() {
    byId("zone-rows").replaceChildren(el("p", "لا توجد مجموعات مناطق محفوظة.", "zone-empty"));
}

function renderSettings() {
    byId("rates-fields").replaceChildren(...config.fields.filter((field) => !field.boolean).map(renderField));
    byId("world-fields").replaceChildren(...config.fields.filter((field) => field.boolean).map(renderField));
    const zones = config.settings?.zones ?? [];
    if (zones.length) byId("zone-rows").replaceChildren(...zones.map(zoneRow));
    else showEmptyZones();
    for (const button of document.querySelectorAll("form button[type=submit], #add-zone")) button.disabled = !managed();
}

async function save(form) {
    if (!managed()) return;
    try {
        const overrides = { ...config.settings.overrides };
        for (const input of form.querySelectorAll("[data-setting]")) {
            if (input.value === "") delete overrides[input.dataset.setting];
            else overrides[input.dataset.setting] = input.type === "number" ? input.valueAsNumber : input.value === "true";
        }
        const zones = form.id === "world-form" ? [...form.querySelectorAll(".zone")].map((row) => ({
            name: row.querySelector('[data-zone="name"]').value,
            regions: row.querySelector('[data-zone="regions"]').value.trim().split(/[\s,،]+/).map((id) => {
                if (!/^(?:0x[0-9a-f]+|[0-9]+)$/i.test(id)) throw new Error("Region ID غير صالح: " + id);
                return Number(id);
            }),
            closed: row.querySelector('[data-zone="closed"]').value === "true",
        })) : config.settings.zones;
        config.settings = await api("settings", "PUT", { revision: config.settings.revision, overrides, zones });
        feedback("تم الحفظ. الإعدادات هتتطبق عند التشغيل التالي لـ Agent.");
        await refreshStatus();
    } catch (error) {
        feedback(error.message, true);
    }
}

function renderSystems() {
    if (!config) return;
    const search = byId("system-search").value.trim().toLowerCase();
    const labels = {
        control: managed() ? ["تحكم متاح", "live"] : ["يتطلب ملف تشغيل", ""],
        monitor: ["مراقبة", "live"],
        partial: ["جزئي", "pending"],
        pending: ["قيد التطوير", ""],
    };
    const rows = config.systems.filter((system) => (system.name + " " + system.group).toLowerCase().includes(search));
    byId("system-rows").replaceChildren(...rows.map((system) => {
        const row = el("tr");
        const state = el("td");
        state.append(badge(...labels[system.state]));
        const detail = el("td", system.detail);
        const questGroup = status?.[profile]?.rpc?.world?.quests?.[system.questCategory];
        if (questGroup) {
            detail.append(el("div", "في الكتالوج " + questGroup.definitions + " · متاح على السيرفر " + questGroup.available));
        }
        if (system.view) {
            const open = el("button", "فتح");
            open.onclick = () => showPage(system.view);
            detail.append(" ", open);
        }
        row.append(el("td", system.name), el("td", system.group), state, detail);
        return row;
    }));
}

async function refreshLogs() {
    try {
        const logs = managed() ? await api("logs") : [];
        const filter = byId("log-filter").value;
        const output = byId("log-output");
        const follow = output.scrollTop + output.clientHeight >= output.scrollHeight - 20;
        output.textContent = logs.filter((line) => !filter || line.service === filter)
            .map((line) => [new Date(line.at).toLocaleTimeString(), line.service, line.stream, line.text].join("  "))
            .join("\n") || (managed() ? "السجل فارغ." : "سجل العمليات متاح لبيئة التشغيل المُدارة.");
        if (follow) output.scrollTop = output.scrollHeight;
    } catch (error) {
        feedback(error.message, true);
    }
}

async function refreshStatus() {
    try {
        status = await api("status");
        if (view === "overview") renderOverview();
        if (view === "systems") renderSystems();
        if (view === "logs") await refreshLogs();
    } catch (error) {
        feedback(error.message, true);
    }
}

function selectProfile(name) {
    profile = name;
    byId("mode").textContent = managed() ? "تشغيل ومراقبة" : "مراقبة";
    byId("mode").className = "tag " + (managed() ? "live" : "");
    feedback("");
    renderSettings();
    renderOverview();
    renderSystems();
    if (view === "logs") refreshLogs();
}

async function init() {
    try {
        config = await api("config");
        for (const key of ["observed", "managed"]) {
            if (config[key]) byId("profile").add(new Option(config[key].name, key));
        }
        byId("profile").disabled = byId("profile").length < 2;
        byId("profile").value = config.managed ? "managed" : "observed";
        selectProfile(byId("profile").value);
        await refreshStatus();
        setInterval(refreshStatus, 3500);
    } catch (error) {
        feedback(error.message, true);
    }
}

document.querySelectorAll("nav button").forEach((button) => {
    button.onclick = () => showPage(button.dataset.view);
});
byId("profile").onchange = (event) => selectProfile(event.target.value);
byId("system-search").oninput = renderSystems;
byId("log-filter").onchange = refreshLogs;
byId("add-zone").onclick = () => {
    byId("zone-rows").querySelector(".zone-empty")?.remove();
    const row = zoneRow();
    byId("zone-rows").append(row);
    row.querySelector("input").focus();
};
for (const form of document.querySelectorAll("form")) {
    form.onsubmit = (event) => {
        event.preventDefault();
        save(form);
    };
}
init();
