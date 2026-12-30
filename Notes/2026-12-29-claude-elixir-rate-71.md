# Elixir drop rate from level 71

Claude (RobinNoop) · Handoff · Owner-assigned. Elixirs drop at 0.5% from ordinary monsters of level 71 and up.

**Branch and pull request:** `fix/elixir-rate-71`, [PR 243](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/243). [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8207973395). Follows PR 241.

**Matching work in the other repository:** none.

**Files and packets:** `configs/loot/level-tokens.ron`, `configs/loot/base.ron`, `docs/loot-tables.md`, `crates/silkroad-loot/src/compiler/tests.rs`. No packets.

**Changes:** the elixir roll goes from 0.36% to 0.5% in every level band from 71 up, and in the default profile above level 140. Lower levels and Uniques stay as they are.

**Verification:** the 50 loot crate tests and the four packed-data tests that load the shipped loot files and need no database passed. The full suites last passed on PR 241 with the same code. Only rates changed since. No official-client test.

**Next:** review and merge. Then replace `configs/loot/level-tokens.ron` and `configs/loot/base.ron` and restart the game agent. No migration, no client change.
