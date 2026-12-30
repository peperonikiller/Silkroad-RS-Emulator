# The dungeons of Arabia

Claude (RobinNoop) · In progress · Assigned by the owner. Priority 12. The second part of Arabia for servers with a highest level of 121 or more: the Baghdad dungeon, the hideout of Kalia and their 11 quests.

**Branch and pull request:** `feature/arabia-dungeon`
Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8210514307

**Matching work in the other repository:** none

**Files and packets:** `game/instance/arabia.rs` (new), `tomb.rs`, `door.rs`, `mod.rs`, `config.rs`, `quest.rs`, `world/{mod,data,spawning}.rs`, `tools/more_quests.py`, `more_quests_data.rs`, `configs/cluster/region_bind_assoc.toml`, docs. No new packets.

## Changes

- Two more parts for the copies of the Pharaoh's Tomb. Kerim opens the way into the dungeon in his conversation, a rift the one into the hideout.
- In the hideout Kalia comes when all other thieves have fallen (local choice after two texts of the client).
- `ARABIA_DUNGEON = 1` and `ARABIA_FIELD_02_BOSS = 1`. A server whose highest level is below 121 does not load them. New switch `arabia-dungeon` and `[game.dungeons.arabia-dungeon] minutes`.
- Quests 1506 to 1516.
- `docs/systems/arabia-dungeon.md`, and the pages about Arabia, closed places, caves and quests.

## Verification

- The tests for the change are in the branch. The full check has not run yet.

## Next

The Sky Temple. No migration. A server with a highest level above 120 needs a restart.
