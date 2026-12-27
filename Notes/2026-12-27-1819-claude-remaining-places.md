# Places that players cannot enter yet

Claude · In progress · Assigned by the owner: find every gate and world that the client offers and the server refuses, and open what the data supports up to level 110. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8133045114).

**Branch and pull request:** `feature/remaining-temples`

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/game/{caves,instance,fortress,egypt_temple}`, `world/spawning.rs`, `configs/cluster/region_bind_assoc.toml`, `docs/systems/`, quests 556 to 558 with their rows in `docs/quest-coverage.tsv`. Packets `705A`, `B05A`, `B045`, `300C`, `705E`, `B05E`, `385F`, without new layouts. Left out: the Dungeon of Vicious Shadows (gates 340 and 341). The opening times of the Egypt temple stay as they are.

## Changes

In progress. Planned: an inventory of all gates and worlds, the Dimensional Desert (gates 357 and 358, level 91), the Cave of Discipline of a fortress, a place for Haroeris with quests 556 to 558, and a decision on floors 5 and 6 of the Qin-Shi tomb.

## Verification

Nothing has run yet.

## Next

Continue on this branch.
