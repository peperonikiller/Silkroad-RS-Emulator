# Count of the available quests

Claude (RobinNoop) · In progress · Owner-assigned. Priority 12.

**Branch and pull request:** `fix/quest-count`
Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8214530853

**Matching work in the other repository:** none

**Files and packets:** `game/quest.rs`, `regional_quest_tests.rs`, `tools/quest_coverage.py`, `docs/npc-quests.md`. No packets.

## Changes

- The status page asked every quest at the highest level of the server. A lamp quest is only for a span of levels, so with a highest level of 140 it missed 30 of them and said 1213. It says 1243 now: every quest with a rule can be started there.
- Nothing changes for players.
- A test covers the lamp quests of all levels with the highest levels 110, 120, 128 and 140.

## Verification

- Pending: full check.

## Next

Nothing. No migration.
