# The temple of Jupiter

Claude (RobinNoop) · Handoff · Assigned by the owner. Priority 12. The second part of Jupiter: the Hall of Worship and the Zealots Hideout in three difficulties, their bosses and 85 quests, for servers with a highest level above 110.

**Branch and pull request:** `feature/jupiter-temple`. Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8204471348

**Matching work in the other repository:** none

**Files and packets:** `game/instance/temple.rs` (new), `tomb.rs`, `door.rs`, `entries.rs`, `keep.rs`, `world/spawning.rs`, `quest.rs`, `tools/more_quests.py`, `more_quests_data.rs`, `configs/cluster/region_bind_assoc.toml`, docs. No new packets.

## Changes

- Six more parts for the copies of the Pharaoh's Tomb, each with its own level, entries, warnings and number of copies. The beginner parts also open without a party.
- `JUPITER_A = 1` and `JUPITER_B = 1`. A server whose highest level is below 111 does not load them. New switch `jupiter-temple` and `[game.dungeons.jupiter-temple] minutes`.
- Portals between the rooms of the bosses. Players walk into them.
- 85 quests. Quest 995 of the first part counted two of its three monsters the wrong way round. That is fixed.
- `docs/systems/jupiter-temple.md`, and the pages about closed places, caves and quests.

## Verification

- Full check on `4eeeb619`: all that ran passed, 1961 and 377 tests, 12 play scenarios and the mall test. Not run, because files or packages are missing here: two winter boss tests, the GM slot test and seven portal test files.

## Next

Arabia and the Sky Temple. No migration. A server with a highest level above 110 needs a restart.
