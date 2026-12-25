import { createInterface } from "node:readline/promises";
import { Writable } from "node:stream";
import { join } from "node:path";
import { setLogin } from "./auth.mjs";

if (!process.stdin.isTTY || !process.env.LOCALAPPDATA) throw new Error("Run in a Windows terminal on the server PC.");
const username = process.argv[2] || "Administrator";
const terminal = createInterface({
    input: process.stdin, terminal: true,
    output: new Writable({ write(_chunk, _encoding, cb) { cb(); } }),
});
try {
    process.stdout.write("New password for " + username + " (input hidden) > ");
    const password = await terminal.question("");
    process.stdout.write("\nConfirm password > ");
    if (password !== await terminal.question("")) throw new Error("Passwords do not match.");
    await setLogin(join(process.env.LOCALAPPDATA, "SilkyRoad", "SMC"), username, password);
    console.log("\nConsole login saved. Sign in at http://localhost:17888/");
} finally { terminal.close(); }
