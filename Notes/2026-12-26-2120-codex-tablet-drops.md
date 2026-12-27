# Monster drops for Ruby and Jade Tablets

Codex · Handoff · Priority 4, stage 2. Level-based tablet and stone drops.

**Branch and pull request** `feature/monster-tablet-drops` · [Draft #135](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/135) · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8110706966) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1)

**Matching work in the other repository** None. Server only.

**Files and packets** configs/loot, crates/silkroad-loot/src/compiler/tests.rs, silkroad-agent/src/game/loot.rs and docs/loot-tables.md. Existing monster drops.

## Changes

The local tablet chance is twice the stone chance. Preserve the existing Unique and Unique2 bonuses. Extend the bands with degree 12 above level 110. See [rates](../docs/loot-tables.md#ruby-and-jade-tablets).

## Verification

On a local agent and migrated PostgreSQL, a private test copy forced only the tablet roll. Three kills of monster 1933 yielded Jade tablets 6319 and 6439 and Ruby tablet 6643. All three pickups succeeded and a new protocol login reloaded the same items. The shipped rates were separately compiled and loaded on the agent. The packed test checks all 336 recipes and saves a pickup of each family at each degree.

Workspace check, 43 loot tests, 35 game-base tests, 1,294 enabled server tests and five opt-in tests passed. Official iSRO 1.696 pickup and reconnect remain pending. Rust client outside scope.

## Next

Deploy both loot files and restart the agent. No migration. Kill a level 1–10 monster, pick up each family and compare the degree and quantity after reconnecting.
