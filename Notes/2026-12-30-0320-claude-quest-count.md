# The last two quests and the count of the available ones

Claude (RobinNoop) · In progress · Owner-assigned. Priority 12.

**Branch and pull request:** `fix/quest-count`
Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8214530853

**Matching work in the other repository:** none

**Files and packets:** `game/quest.rs`, `more_quests_data.rs`, `tools/more_quests.py`, `regional_quest_tests.rs`, `tools/quest_coverage.py`, `docs/npc-quests.md`. No packets.

## Changes

- Quests 854 and 904, the deliveries of hunters and thieves at level 115 from the traders `NPC_KT_COMMERCE1` and `2` to `NPC_CA_COMMERCE1`/`2`. They were left out because the server ended at level 110. Same form as the other deliveries (833 to 864, 883 to 914), 3,048,200,100 job experience from the client data.
- The status page asked every quest at the highest level of the server. A lamp quest is only for a span of levels, so with a highest level of 140 it missed 30 of them and said 1213. It says 1245 now. The other three of the 1248 quests are a guide entry and two notices.
- Nothing else changes for players.
- A test covers the lamp quests of all levels with the highest levels 110, 120, 128 and 140.

## Verification

- Pending: full check, official client.

## Next

Nothing. No migration. The two quests need a server with a highest level of 115 or more.
