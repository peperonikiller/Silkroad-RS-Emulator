# Broken weapon repair at the gold boundary

Codex · Handoff · Roadmap priority 1, stages 1–2. Check that a broken sword stays broken one gold short and that a repeated successful repair is free.

**Branch and pull request:** `test/broken-weapon-repair-boundary`, [draft #36](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/36)

**Matching work in the other repository:** None required.

**Files and packets:** `silkroad-agent/examples/npc_menu_probe.rs`, `silkroad-agent/src/game/merchant.rs`, `docs/npc-merchants.md`. Existing repair request and response, durability, character stats and login inventory. No wire changes.

## Changes

Added the broken-poor native probe scenario, a second request to broken-weapon and a packed server test for 489 gold, exact payment and replay. The probe verifies the total debit on the fixed-weapon login. No gameplay changes.

## Verification

Staged whitespace and scope checks passed. Independent Python arithmetic and source checks agreed on 490 gold, 99,448 remaining, and a free replay. Rust execution is unverified. Cargo was unavailable for the workspace, package tests, example and focused regression. Official 1.696 and Rust clients were unavailable. No sessions or saved characters touched.

## Next

Use a disposable migrated database and local 1.696 Media.pk2. Run the focused test and probe instructions in [merchant checks](../docs/npc-merchants.md#reconnect-regression). At highest level 73 run broken-poor twice with 489 gold, expecting unchanged 0 durability and 7 maximum physical attack on login. Separately run broken-weapon then fixed-weapon with 99,938 starting gold. Expect 47 durability, 42 attack and one debit. Repeat with each client. No migration, service restart or matched revision required.
