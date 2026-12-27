# Berserk level and the Test Arena

Claude (RobinNoop) · Handoff · Roadmap: official-client compatibility, quests. Assigned by the owner. The berserk level of a character, the Test Arena and the quest chains that raise the level. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8089335733).

**Branch and pull request:** `feature/berserk-level`. Builds on [118](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/118) and [119](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/119), merge those first

**Matching work in the other repository:** none yet.

**Files and packets:** a migration, quest transaction and quest rules, `game/instance`, `game/ground.rs`, `game/visibility.rs`, `login/charselect.rs`, `tools/more_quests.py`; `30DF`, `3013`, the spawn of players, `704C`, `B04C`

## Changes

- Migration `20261231020000_berserk_level.sql`: `characters.berserk_level`. The quest reward writes it in the transaction of the quest. It never falls.
- `30DF` to the player and everybody near, and the level in `3013` and in the spawn of other players. Code that needs the level reads the component `crate::game::hwan::BerserkLevel`.
- The Test Arena and the summoning rituals as copies for one player, in `game/instance/trial.rs`. Switch `test-arena`, on by default.
- Rules for quests 346 to 373, and the levels for 660, 662, 664 and 666. Quests 643 to 666 are no longer locked. The audit has 785 available quests instead of 733.
- An [energy of life](../docs/systems/energy-of-life.md) (23448 to 23451) needs berserk level 1 to 4. The server refuses a level that is too low with `18F7`.
- `tools/more_quests.py` lost speeches with a line break inside. It reads them now. This also fills in speech numbers that were 0 in 133 older quests. No other value of them changed. All of them were read again against the texts, see quests 38, 44, 45 and 46 below.
- After a review of the branch:
  - A warded ghost keeps no states or curses, and no new ones start.
  - With `test-arena` off, a taken quest stays in the book and can be given up. Only accepting it and the way into the arena are refused.
  - A bell wakes one ghost at a time, by character. The ghost gives no experience, loot or berserk points, also not for a pet.
  - Pets do not carry the traps 23334, 23339 and 23454. All other ways out of the bag were closed already.
  - Traps of Eradication are ready again after 10 seconds, as in `itemdata.txt`.
  - A refusal at the arena without words of its own uses the code of `B05A`.
  - A caught monster counts as dead at once. Whoever survived a test never hears that it failed.
  - Quest 46 showed the text of another stable keeper. 38 and 44 used a line that does not exist, and 45 left out its task.
- What the data says, what is inferred and what is a local choice: [Test Arena](../docs/systems/test-arena.md).

## Verification

- Automatic, on the merge with main 1ee91f4, all passed: 985 agent tests (all that need no data or database), 15 of the persistence crate, and both `full_schedule` tests, each alone. The 28 tests of the data crate and 194 of the protocol passed before the review. Neither crate has changed since.
- With an own empty PostgreSQL that got all 75 migrations and was deleted afterwards: the quest, instance, item and login tests that need a database. One new test turns in 660, 353 and 662 in the real transaction and reads levels 3, 3 and 4 after a new login.
- With the client archives: both arena maps, monsters and levels, the trap skills, the items with a berserk level, the quest routes, every further quest from offer to reward, the tomb and the Donwhang cave.
- They cover success, failure, death, surviving, refusals, full bag, abandoning, a lost connection, a new login, two players in separate copies, and one level update for the others nearby. A player who arrives later reads the level in the spawn packet.
- Full run at `d2a402a`, on main `ae5096c` with both pull requests above: 1,380 regular tests and 244 with PostgreSQL passed, and all 12 scripted play scenarios. Not run there: `gm_is_limited_to_the_selected_slot` (needs a prepared GM character) and three portal test files (npm packages not installed). Both came with main.
- Official client: not tested. The steps are in the document.
- Rust client: not tested. It needs the shared crates of this revision for `30DF`.

## Next

- Apply the migration and restart the agent.
- Test with the official client. Most uncertain: whether the client lets a player use the quest items (bell, traps, energy, crystals), and whether the soldiers are a fair fight.
