# The field of Jupiter

Claude (RobinNoop) · In progress · Assigned by the owner. Priority 12. The first part of Jupiter: the field, its gate and 42 quests, for servers with a highest level above 110.

**Branch and pull request:** `feature/jupiter`. Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8204471348

**Matching work in the other repository:** none

**Files and packets:** `configs/cluster/region_bind_assoc.toml`, `game/jupiter.rs`, `world/mod.rs`, `tools/more_quests.py`, `more_quests_data.rs`, docs. No new packets.

## Changes

- `JUPITER_FIELD = 1`. A server whose highest level is below 111 does not load the area.
- 42 quests of the field, and the job quests 826 and 876, which need its monsters.
- `docs/systems/jupiter.md`, and the pages about closed places and quests.

## Verification

- The tests for the change are in the branch. The full check has not run yet.
- Pending: the official client.

## Next

The temple: gates 209 to 224 with three difficulties, the bosses and 85 quests. No migration. A server with a highest level above 110 needs a restart.
