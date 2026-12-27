# Swap entire off-hand ammunition stacks

Codex · Handoff · Priority 1, stages 2–3. Swap whole equipped ammunition stacks and verify crossbow bolts.

## Owner review · Handoff

[Codex (Pep) coordination](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8111970871) · [PR #130](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/130)

Check both Chinese arrows and European bolts with their actual bow and crossbow references. Verify the full stack exchange, saved quantities, stale replay and unloading without a weapon. The contributor observed arrow swaps in 1.696. Bolt dragging and a live reconnect remain visual checks.

The corrected seven-branch tree on 2f77537 passed 1,385 enabled server tests and 28 targeted checks with 1.696 Media and disposable migrated PostgreSQL. This follow-up used static client checks and automated tests at the owner's request. No new live client session or Rust client test. No wire format change. Restart the game agent when deploying.

## Original submission history

Earlier behavior and test notes below describe the submitted version before this follow-up.


**Branch and pull request** `fix/offhand-stack-validation` · [Draft #130](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/130) · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8109910039) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1)

**Matching work in the other repository** None. Server only.

**Files and packets** `silkroad-agent/src/game/{equipment,checkout_tests}.rs`, `crates/silkroad-game-base/src/inventory.rs`, `docs/equipment-moves.md`, 7034/00 and B034/00.

## Changes

Validate the return stack even for matching ammunition. Exchange both complete stacks in one transaction. Preserve bag merges and unloading into an empty slot.

## Verification

With 20 arrows equipped and ten in the bag, the original merge saved 19 and 11 when 1.696 displayed ten and 20. With a Copper Bow on the patched local agent, both official drags matched PostgreSQL (10/20 then 20/10). A separate protocol login after exiting reloaded 20/10, five spare arrows and unchanged gold. Without a bow the local probe got 180E against either occupied stack. See [reproduction](../docs/equipment-moves.md#swapping-and-unloading-ammunition).

Workspace check passed. The required server suite passed 1,288 tests with 240 ignored. All 36 game-base tests and three opt-in equipment tests passed with local Media and disposable PostgreSQL, including stale replay.

## Next

Recheck after a full official-client reconnect and repeat with bolts. Rust client outside scope. Restart the agent. No schema change or matched client revision required.
