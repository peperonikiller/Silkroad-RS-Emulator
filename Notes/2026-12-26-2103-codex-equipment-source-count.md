# Reject equipment moves larger than the source

Codex · Handoff · Priority 1, stage 2. Check the requested count before a weapon change can stow the off-hand.

**Branch and pull request** `fix/equipment-source-count` · [Draft #131](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/131) · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8110411950) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1)

**Matching work in the other repository** None. Server only.

**Files and packets** `silkroad-agent/src/game/equipment.rs`, `docs/equipment-moves.md`, 7034/00 and B034/00.

## Changes

Validate the requested count before planning either the direct move or a main-hand change with automatic stow. Preserve zero-count handling for equipment.

## Verification

Against 7662498 on a local agent and migrated PostgreSQL, requesting two bows from a single Copper Bow in 19 moved it to 6 and reported two. With a sword and shield equipped, the same request instead reported one and stowed the shield. Both changes persisted. Both regression cases failed before the fix.

On the patched agent, repeated count-two requests returned InvalidTarget in both setups. A fresh protocol connection showed unchanged slots and gold. Retrying with one equipped the bow and, when applicable, put the sword in 19 and the shield in 17. An oversized reverse move failed. Another reconnect confirmed the saved items and gold. Count zero still equipped one bow. Requesting 21 of 20 equipped arrows also failed without changes. See [steps](../docs/equipment-moves.md#equipment-move-counts).

Workspace check passed. The required server suite passed 1,295 tests with 240 ignored. All 35 game-base tests and four opt-in equipment and persistence tests passed with local Media and disposable PostgreSQL.

## Next

Official iSRO 1.696 verification on this branch remains open. The UI has no known way to request two of one weapon. Compare valid drags, shield stow and reconnect. Rust client outside scope. Restart the agent. No migration or matched client revision required.
