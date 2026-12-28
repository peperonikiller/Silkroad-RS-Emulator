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
- Locked agent build and workspace check passed. The agent, protocol and agent-persistence library and binary suites passed 1,694 tests with 349 ignored. Separately ran the asset-backed party range, union and leveling simulation tests successfully.
- Rust client outside the assigned server scope. No Rust client run.

## Remaining checks

Restart the agent to deploy. No migration added by this change. Confirm the 1.696 client, reconnect after a patched kill, check multiplayer in-game and collect independent observations at larger mastery gaps and higher levels. Session rates and intermediate rounding remain estimates.
