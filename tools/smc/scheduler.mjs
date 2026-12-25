import { randomUUID } from "node:crypto";
import { readFileSync, renameSync, writeFileSync } from "node:fs";

const minute = 60_000;
const warnings = [15, 5, 1];

function validate({ enabled, time, days }) {
    if (typeof enabled !== "boolean" || typeof time !== "string" || !/^([01]\d|2[0-3]):[0-5]\d$/.test(time)
        || !Array.isArray(days) || !days.length || days.length > 7 || new Set(days).size !== days.length
        || days.some(d => !Number.isInteger(d) || d < 0 || d > 6)) {
        throw new Error("Invalid schedule");
    }
    return { enabled, time, days: [...days].sort() };
}

// Construct local calendar days, not 24-hour offsets. Skip nonexistent times
// in spring and use only the first occurrence of a repeated hour in fall.
export function nextStart(plan, now) {
    if (!plan.enabled) return null;
    const [hour, minutes] = plan.time.split(":").map(Number);
    const date = new Date(now);
    for (let i = 0; i <= 14; i++) {
        const at = new Date(date.getFullYear(), date.getMonth(), date.getDate() + i, hour, minutes);
        if (plan.days.includes(at.getDay()) && at.getHours() === hour && at.getMinutes() === minutes
            && at.getTime() >= now + minute) return at.getTime();
    }
    throw new Error("No valid restart time.");
}

export function scheduler({ file, notice, restart, audit, now = Date.now }) {
    let plan = { enabled: false, time: "04:00", days: [0,1,2,3,4,5,6], revision: "initial",
        next: null, warning: null, last: null };
    let busy = false;
    let fault = "";
    try {
        const saved = JSON.parse(readFileSync(file, "utf8"));
        const config = validate(saved);
        if (typeof saved.revision !== "string" || (config.enabled &&
            (!Number.isSafeInteger(saved.next) || nextStart(config, saved.next - minute) !== saved.next))) {
            throw new Error("Invalid saved time");
        }
        plan = { ...config, revision: saved.revision, next: config.enabled ? saved.next : null,
            warning: saved.warning, last: saved.last };
        if (plan.last?.status === "running") plan.last.status = "unconfirmed";
    } catch (e) {
        if (e.code !== "ENOENT") fault = "Cannot read the schedule. Review and save it again.";
    }

    function persist(update) {
        const value = { ...plan, ...update };
        const tmp = file + ".tmp";
        writeFileSync(tmp, JSON.stringify(value), { mode: 0o600, flush: true });
        renameSync(tmp, file);
        plan = value;
    }
    const view = () => ({ ...plan, busy, fault, zone: Intl.DateTimeFormat().resolvedOptions().timeZone });
    function save(body) {
        if (busy || body?.revision !== plan.revision) {
            return [409, { error: busy ? "Schedule busy. Try again shortly." : "Schedule changed. Refresh the page." }];
        }
        const config = validate(body);
        if (!fault && config.enabled === plan.enabled && config.time === plan.time &&
            String(config.days) === String(plan.days)) return [200, view()];
        const next = nextStart(config, now());
        persist({ ...config, revision: randomUUID(), next, warning: null });
        fault = "";
        audit("schedule-saved", { ...config, next });
        return [200, view()];
    }

    async function tick() {
        if (busy || fault || !plan.enabled) return;
        const { next, warning } = plan;
        const remaining = next - now();
        // Allow a few polling cycles of jitter. Never replay missed notices.
        const lead = warnings.find(m => remaining <= m * minute && remaining > m * minute - 15_000);
        if (remaining > 0 && (!lead || warning?.minutes === lead)) return;
        busy = true;
        try {
            if (remaining > 0) {
                const record = { minutes: lead, accepted: false };
                // Claim before I/O so a console restart cannot replay this send.
                persist({ warning: record });
                let accepted = false;
                try {
                    const [code, reply] = await notice({ id: randomUUID(),
                        message: "Scheduled server restart in " + lead + (lead === 1 ? " minute." : " minutes.") +
                            " Please find a safe place and log out." });
                    accepted = code === 200 && reply?.nodes === 2;
                } catch { /* An uncertain delivery is never counted as accepted. */ }
                persist({ warning: { ...record, accepted } });
                audit("schedule-notice", { next, minutes: lead, accepted });
                return;
            }
            const status = remaining < -15_000 ? "missed" :
                warning?.minutes === 1 && warning.accepted === true ? "running" : "unwarned";
            // Advance the durable schedule before requesting shutdown, even on failure.
            persist({ next: nextStart(plan, now()), warning: null, last: { at: next, status } });
            audit("schedule-due", plan.last);
            if (status !== "running") return;
            let result;
            try { result = await restart(next); }
            catch { result = "unconfirmed"; }
            persist({ last: { at: next, status: result } });
            audit("schedule-result", plan.last);
        } catch {
            fault = "Scheduling paused. Check disk access and save the schedule again.";
            audit("schedule-error", { next });
        } finally { busy = false; }
    }
    return { view, save, tick };
}
