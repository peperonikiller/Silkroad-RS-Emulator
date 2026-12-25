import { randomBytes, scrypt, timingSafeEqual } from "node:crypto";
import { mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { promisify } from "node:util";

const derive = promisify(scrypt);
const options = { N: 32768, r: 8, p: 3, maxmem: 64 * 1024 * 1024 };
const file = dir => join(dir, "portal-login.json");

// Only the console setup command can create or replace the verifier.
export async function setLogin(dir, username, password) {
    if (!username || username.length > 64 || password.length < 12 || password.length > 256) {
        throw new Error("Use a username of 1–64 characters and a password of 12–256 characters.");
    }
    const salt = randomBytes(32).toString("hex");
    const hash = (await derive(password, salt, 32, options)).toString("hex");
    mkdirSync(dir, { recursive: true, mode: 0o700 });
    const temp = file(dir) + "." + randomBytes(8).toString("hex");
    writeFileSync(temp, JSON.stringify({ version: 1, username, salt, hash }), { flag: "wx", mode: 0o600 });
    renameSync(temp, file(dir));
}

export function localAccess(dir, now = Date.now) {
    const sessions = new Map();
    let attempts = [];
    let pending = false;
    function verifier() {
        try {
            const data = JSON.parse(readFileSync(file(dir), "utf8"));
            if (data.version === 1 && typeof data.username === "string" && data.username &&
                [data.salt, data.hash].every(v => typeof v === "string" && /^[a-f0-9]{64}$/.test(v))) return data;
        } catch { /* Missing or unreadable credentials must keep the console locked. */ }
        return null;
    }
    return {
        async login(body) {
            const saved = verifier();
            if (!saved) return [503, { error: "Run node configure-login.mjs in the console folder on the server PC." }];
            attempts = attempts.filter(at => now() - at < 60000);
            if (pending || attempts.length >= 5) return [429, { error: "Please wait a minute before trying again." }];
            const denied = [401, { error: "Incorrect username or password." }];
            const { username, password } = body ?? {};
            if (typeof username !== "string" || typeof password !== "string" ||
                !password || password.length > 256 || username.length > 64) return denied;
            attempts.push(now());
            pending = true;
            try {
                const actual = await derive(password, saved.salt, 32, options);
                if (!timingSafeEqual(actual, Buffer.from(saved.hash, "hex")) || username !== saved.username) return denied;
                attempts = [];
                const key = randomBytes(32).toString("hex");
                if (sessions.size >= 8) sessions.delete(sessions.keys().next().value);
                sessions.set(key, { until: now() + 8 * 3600000, salt: saved.salt });
                return [200, { key, username }];
            } finally { pending = false; }
        },
        authorized(key) {
            const session = sessions.get(key);
            if (session && now() < session.until && session.salt === verifier()?.salt) return true;
            sessions.delete(key);
            return false;
        },
        logout(key) { sessions.delete(key); },
    };
}
