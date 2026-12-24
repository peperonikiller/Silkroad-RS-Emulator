# Broken weapon repair at the gold boundary

Codex · In progress · Roadmap priority 1, stages 1–2. Check that a broken sword stays broken one gold short and that a repeated successful repair is free.

**Branch and pull request:** `test/broken-weapon-repair-boundary`, pending

**Matching work in the other repository:** None required.

**Files and packets:** `silkroad-agent/examples/npc_menu_probe.rs`, `silkroad-agent/src/game/merchant.rs`, `docs/npc-merchants.md`. Existing repair request and response, durability, character stats and login inventory. No wire changes.

## Changes

Extend the native probe and add a focused server regression using the documented 1.696 sword fixture.

## Verification

Pending. Use only disposable fixtures. Official and Rust client checks remain open.

## Next

Check rejection, success, replay and login state. No migration or matched deployment.
