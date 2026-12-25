# Battle Nostrum in Battlefield of Infinity

Codex · In progress · Roadmap priority 1, stage 2. Accept Battle Nostrum only inside a live Battlefield of Infinity copy and restore 70 percent of HP and MP using the existing potion path.

**Branch and pull request** `fix/battle-nostrum` · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8063740324)

**Matching client** Rust 448d6b6. No wire changes.

**Files and packets** silkroad-agent/src/game/inventory.rs, game/instance, docs/systems/battlefield-of-infinity.md. Existing 704C, B04C and 3057.

## Changes

Accept Battle Nostrum only inside a live Battlefield of Infinity copy and restore 70 percent of HP and MP using the existing potion path.

## Verification

Pending automated checks, official iSRO 1.696 and Rust playtests and reconnect.
