# The Sky Temple

Claude (RobinNoop) · Handoff · Assigned by the owner. Priority 12. Shambhala and the Temple of Destruction for servers with a highest level of 125 or more.

**Branch and pull request:** `feature/sky-temple`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/247
Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8213108774

**Matching work in the other repository:** none

**Files and packets:** `configs/cluster/region_bind_assoc.toml`, `game/late_areas.rs`, `game/more_quests.rs`, `more_quests_data.rs`, `world-uniques-1696.tsv`, `silkroad-data/src/teleport.rs`, `tools/more_quests.py`, tests, docs. No new packets.

## Changes

- The areas `OTHER_SKYTEMPLE_A`, `_B` and `_C` are 1. A server whose highest level is below 125 (A) or 131 (B, C) does not load them.
- The monk in Taklamakan leads to the Ice and the Fire Temple, the Ancient Prophets in Baghdad and Hotan to the Temple of Destruction.
- Level 131 for the Temple of Destruction, after the settings of its world. The links say 125.
- The four unique monsters of the Temple of Destruction, back after three to six hours (local choice).
- Quests 1780 to 1805. Monsters and rewards come from the task texts.
- `docs/systems/sky-temple.md`, and the pages about closed places, caves and quests.

## Verification

- Full check on `48008264`: all that ran passed, 1964 and 382 tests, 12 play scenarios and the mall test. Not run, because files or packages are missing here: two winter boss tests, the GM slot test and seven portal test files.
- Official client: the refusal by level, all three areas, signing in inside, the way back to Hotan, quest 1780 and the first counts of 1781 and 1798. See the page for what was not tried.
- Rust client: not tried.

## Next

To decide: what monsters above level 140 leave. The loot tables end there. No migration. A server with a highest level above 124 needs a restart.
