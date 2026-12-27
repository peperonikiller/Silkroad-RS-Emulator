# Monster drops for Ruby and Jade Tablets

Codex · In progress · Priority 4, stages 1–3. Add usable tablets by monster level.

**Branch and pull request** `feature/monster-tablet-drops` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8110706966) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1)

**Matching work in the other repository** None. Server only.

**Files and packets** configs/loot, silkroad-agent/src/game/loot.rs, docs/loot-tables.md. Existing monster drops.

## Changes

Add level-appropriate recipes to monster loot and check their processing results.

## Verification

Pending local server, PostgreSQL and 1.696 checks. Rust client outside scope.

## Next

Examine the tablet definitions and level bands, then test generation and pickup.
