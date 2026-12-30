# The field of Jupiter

Claude (RobinNoop) · Handoff · Assigned by the owner. Priority 12. The first part of Jupiter: the field, its gate and 42 quests, for servers with a highest level above 110.

**Branch and pull request:** `feature/jupiter`. Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8204471348

**Matching work in the other repository:** none

**Files and packets:** `configs/cluster/region_bind_assoc.toml`, `game/jupiter.rs`, `world/mod.rs`, `tools/more_quests.py`, `more_quests_data.rs`, docs. No new packets.

## Changes

- `JUPITER_FIELD = 1`. A server whose highest level is below 111 does not load the area.
- 42 quests of the field, and the job quests 826 and 876, which need its monsters.
- `docs/systems/jupiter.md`, and the pages about closed places and quests.

## Verification

- Full check on `42c06b31`: all that ran passed, 1952 and 376 tests, 12 play scenarios and the mall test. Not run, because files or packages are missing here: two winter boss tests, the GM slot test and seven portal test files.
- The official client, 29 December on the local server: the gate in both directions and its refusal below level 106, three quests from the offer to the reward, a new sign-in, a death, and the camp as a return point. See the page for what was not tried.

## Next

The temple: gates 209 to 224 with three difficulties, the bosses and 85 quests. No migration. A server with a highest level above 110 needs a restart.
