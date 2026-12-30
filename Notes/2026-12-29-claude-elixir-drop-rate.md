# Elixir drop rate

Claude (RobinNoop) · Handoff · Owner-assigned. Slightly raise the drop chance of reinforcement elixirs.

**Branch and pull request:** `fix/elixir-drop-rate`, [PR 241](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/241). [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8207284881).

**Matching work in the other repository:** none.

**Files and packets:** `configs/loot/level-tokens.ron`, `configs/loot/base.ron`, `docs/loot-tables.md`, `crates/silkroad-loot/src/compiler/tests.rs`. No packets.

**Changes:** every elixir roll of ordinary monsters is 1.5 times as likely: 0.20–0.30% becomes 0.30–0.45%. The factor is the agent's reading of "slightly". Monsters up to level 20 still drop none. Uniques keep their 10 elixirs.

**Verification:** based on server main `255c27b2`, the regular suite passed 1,952 tests and the packed-data suite 376, none failed. Three packed-data tests need a newer `Media.pk2` or a GM character and did not run. The recovery scenarios were not run. No official-client test.

**Next:** review and merge. Then replace `configs/loot/level-tokens.ron` and `configs/loot/base.ron` and restart the game agent. No migration, no client change.
