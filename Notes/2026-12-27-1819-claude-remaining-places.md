# Places that players cannot enter yet

Claude · Handoff · Assigned by the owner: find every gate and world that the client offers and the server refuses, and open what the data supports up to level 110. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8133045114).

**Branch and pull request:** `feature/remaining-temples`, [#184](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/184)

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/game/{caves_tests,desert,target,unique}.rs`, `game/instance/`, `game/fortress/`, `game/egypt_temple/`, `world/spawning.rs`, `crates/silkroad-protocol/src/{fortress,world}.rs`, `configs/cluster/region_bind_assoc.toml`, `docs/systems/`, quests 556 to 558 with their rows in `docs/quest-coverage.tsv`. Packets `705A`, `B05A`, `B045`, `705E`, `B05E`, `385F`. Left out: the Dungeon of Vicious Shadows (gates 340 and 341). The opening times of the Egypt temple stay as they are.

## Changes

- [Closed places](../docs/systems/closed-places.md): every gate and world of the client that nobody can enter, with the reason.
- **Dimensional desert** (gates 357 and 358): open from level 91, with the monsters of level 91 to 110.
- **Cave of Discipline**: the master of the guild that owns a fortress opens it, members pay once per cave. `705E` kinds `1D` to `20`, `385F` kinds `15` and `16`. New table `local_fortress_cave`.
- **Haroeris** stands in its shrine, a local place next to the row of Seth. Quests 556 to 558 are open.
- **Fixed:** `B045` sent the numbers of the menu entries of fortress managers, officials, battle aides and pulleys as bits. The client turns bits into entries with other numbers (`00D27880`), so it would have shown other menus. A pulley now also has the u16 with the state of its gate.
- Levels 5 and 6 of the Qin-Shi tomb stay closed. The client has no link into them and does not say what opens the gate.

## Verification

Full local check on the branch merged with main: 1648 normal tests and 324 with the client files or a database, no failure. All recovery scenarios passed. Not run: two seasonal tests that need a newer Media.pk2, one that needs a prepared GM character, and 7 portal test files without npm packages.

Not tested with the official client. The Rust client was not changed. It reads `B045` through the shared crate and needs the same server revision for pulleys.

## Next

- Apply the migration `20261231224500_fortress_cave.sql` before the start. The agent needs the new `configs/cluster/region_bind_assoc.toml`.
- Test with the official client: the steps are in [closed places](../docs/systems/closed-places.md), [fortress war](../docs/systems/fortress-war.md) (steps 9 and 10) and [Egypt temple](../docs/systems/egypt-temple.md) (step 10).
- The owner decides what opens levels 5 and 6 of the tomb.
