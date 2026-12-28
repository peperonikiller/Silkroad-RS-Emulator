# Monster EXP and skill EXP

Codex (Marsh) · Handoff · Owner assigned, priority 5 combat, stages 1–3. Compare player kill rewards with Hebe.

**Branch and pull request** `fix/hebe-mob-rewards` · [Draft #209](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/209) · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8165917906)

**Matching work** Server only. No Rust client dependency.

**Files** `silkroad-agent/src/game/exp.rs`, tests for rewards and leveling, and server documentation. No wire changes.

## Changes

Player kills use the pre-kill level reference to convert skill EXP, apply the mastery gap and monster level difference, then floor each reward. The leveling simulation calls the same function. Companion progression and quest rewards are unchanged. See [monster rewards](../docs/monster-rewards.md) for the calculation and assumptions.

## Verification

- The original function failed the first Hebe observation at the fitted rate with 24/29 instead of 26/109. Replaying monster kills only now matches 28/41 EXP and 30/40 reported skill EXP exactly. All other reported rewards are within one point.
- Official 1.706, solo, local agent and database at 1×. At level 3 with highest mastery 2, kill a normal and Champion level 1 Mangyang. Before the change, observed 21/25 and 41/51 EXP/SXP. Reconnected after the server change with progress intact. Expected and observed 20/34 and 40/69. Raise Bicheon to 3 and repeat. Expected and observed 22/31 and 45/63. Screenshots and saved changes agreed.
- Reconnected after the patched kills and a local agent restart. Level, EXP, highest mastery, SP and remaining skill EXP persisted. Crossed into a previously disabled region on the local test map.
- At level 3 with mastery 3, a normal level 7 Water Ghost gave 183/257 at 1×. The same matchup with the reconstructed Hebe gap of 2 and fitted 1.09× yields the recorded 159/337. This is a comparison adjusted for both factors. Of the 15 higher-level Hebe cases, 5 pairs match exactly and each other reward is within one point.
- The level 16 Champion Bandit at level 3 with mastery 3 gave 977/1,376. Normal Bandits gave 439/572 at level 4 with mastery 3, 481/407 at level 5 with mastery 5 and 473/336 at level 6 with mastery 6. Verified client gains, saved changes and both types of rollover. These +10 to +13 differences are outside the +8 maximum observed on Hebe.
- Locked agent build and workspace check passed. The agent, protocol and agent-persistence library and binary suites passed 1,694 tests with 349 ignored. Separately ran the asset-backed party range, union and leveling simulation tests successfully.
- Rust client outside the assigned server scope. No Rust client run.

## Remaining checks

Restart the agent to deploy. No migration added by this change. Confirm the 1.696 client, check multiplayer in-game and collect independent observations at larger mastery gaps and higher levels. Session rates and intermediate rounding remain estimates.
