import test from "node:test";
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";

test("public Players tools reach the authenticated console through explicit routes", () => {
    const routes = readFileSync(new URL("./portal-routes.caddy", import.meta.url), "utf8");
    const paths = routes.split(/\r?\n/).find(line => line.startsWith("@portal path ")).split(/\s+/);
    for (const action of ["players", "radar", "map-tile", "holdings"]) {
        assert.ok(paths.includes("/api/" + action), action);
    }
    for (const internal of ["/api/*", "/api/health", "/api/local-session", "/operator", "/api/logs"]) {
        assert.ok(!paths.includes(internal), internal);
    }
});
