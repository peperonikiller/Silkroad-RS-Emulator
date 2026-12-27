# Forgotten World

Claude (RobinNoop) · Handoff · Owner assignment, not tested with the official client yet. Dimension Holes open an own copy of the Forgotten World for a party, and 88 more quests are offered.

**Claim:** [Contributor board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8109518486)

**Branch and pull request:** `feature/forgotten-world`, [pull request](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/144)

**Matching work in the other repository:** none needed. A Rust client that should show the gate of a hole needs the shared crates of this revision.

**Files and packets:** `silkroad-agent/src/game/instance/`, `game/quest.rs`, `game/more_quests*.rs`, `game/checkout.rs`, `tools/more_quests.py`, `tools/unoffered_quests.py`. `704C`, `B04C`, `705A`, `B05A`, `B045`, the spawn of building 19076, `30D4`, `7515`.

## Changes

See [the system page](../docs/systems/forgotten-world.md) for the messages with their addresses, the rules and the local choices. The quests are in [NPC quests](../docs/npc-quests.md).

- 22 worlds use the existing copies. There is no migration. The shipped `region_bind_assoc.toml` loads four more areas.
- New: `[game.dungeons.forgotten-world]` and the switch `forgotten-world`, on by default.
- A quest can let the player choose one of several items at its end. The choice is stored with the turn-in.
- The announcement about a unique in a copy goes only to that copy.

## Verification

- Unit tests of `silkroad-agent` (1076) and `silkroad-protocol` (208): passed. `cargo check`: no new warnings.
- With the archives of the 1.696 client: all 22 worlds have their monsters, rulers, exits, pillars and a floor at the arrival. All 389 further quests lead to their reward. `packed_quest_routes` reports 873 of 873.
- Full run on the merge de1502f with main: 1461 regular tests, 256 tests with PostgreSQL, the mall test and 12 play-through scenarios passed.

Official client: not run. Rust client: not run.

## Next

- Test with the official client in the order of the system page. The window of the gate and the arrival points are the least certain parts.
- The owner should look at the local numbers: 120 minutes, 10 minutes for an unused gate, and the chance of 0.002 for a Dimension Pillar.
- Restart the agent after the merge. `configs/cluster/region_bind_assoc.toml` needs the four `GOD_` areas on 1, as in the shipped file. No migration and no matched client revision is needed.
- Open: the talisman book (717, 757, 784, 799), the Ghost Curse (806) and the doors inside the maps.
