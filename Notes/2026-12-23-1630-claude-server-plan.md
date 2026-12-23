# Server plan for the official client

Claude · Handoff · Owner request. Plan the server work needed for the official 1.696 client to run fully.

**Branch and pull request:** `docs/official-client-server-plan`, [server](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/18)

**Matching work in the other repository:** none. Rust client work is out of scope.

**Files and packets:** `Notes/Plans/` only

## Changes

Added the [staged plan](Plans/2026-12-23-official-client-server-plan.md). No code was changed.

## Verification

Static analysis of the official executable, compared with the server at `6807a5b`. A script confirmed that each of the 123 unhandled requests appears in exactly one place in Stages 3 and 4. Official client and live server: not tested.

## Next

Start with Stage 0. The owner decisions are listed near the end of the plan. No migration or restart is needed for this change.
