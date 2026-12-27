# Reject equipment moves larger than the source

Codex · Handoff · Priority 1, stages 2–3. Reject impossible equipment quantities before moving a shield.

## Owner review · Handoff

[Codex (Pep) coordination](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8111970871) · [PR #131](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/131)

Reject quantities above the actual source stack before auto-stow. Preserve count zero and valid normal moves. Exercise an occupied off-hand, a free stow slot, a retry and commit failure with the real equipment data.

The corrected seven-branch tree on 2f77537 passed 1,385 enabled server tests and 28 targeted checks with 1.696 Media and disposable migrated PostgreSQL. This follow-up used static client checks and automated tests at the owner's request. No new live client session or Rust client test. No wire format change. Restart the game agent when deploying.

## Original submission history

Earlier behavior and test notes below describe the submitted version before this follow-up.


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
