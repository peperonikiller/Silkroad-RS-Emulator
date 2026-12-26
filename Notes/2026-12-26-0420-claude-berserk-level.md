# Berserk level and the Test Arena

Claude (RobinNoop) · Handoff · Roadmap: official-client compatibility, quests. Assigned by the owner. The berserk level of a character, the Test Arena and the quest chains that raise the level. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8089335733).

**Branch and pull request:** `feature/berserk-level`, with main 1ee91f4 merged

**Matching work in the other repository:** none yet.

**Files and packets:** a migration, quest transaction and quest rules, `game/instance`, `game/ground.rs`, `game/visibility.rs`, `login/charselect.rs`, `tools/more_quests.py`; `30DF`, `3013`, the spawn of players, `704C`, `B04C`

## Changes

- Migration `20261231020000_berserk_level.sql`: `characters.berserk_level`. The quest reward writes it in the transaction of the quest. It never falls.
- `30DF` to the player and everybody near, and the level in `3013` and in the spawn of other players. Code that needs the level reads the component `crate::game::hwan::BerserkLevel`.
- The Test Arena and the summoning rituals as copies for one player, in `game/instance/trial.rs`. Switch `test-arena`, on by default.
- Rules for quests 346 to 373, and the levels for 660, 662, 664 and 666. Quests 643 to 666 are no longer locked. The audit has 785 available quests instead of 733.
- An [energy of life](../docs/systems/energy-of-life.md) (23448 to 23451) needs berserk level 1 to 4. The server refuses a level that is too low with `18F7`.
- `tools/more_quests.py` lost speeches with a line break inside. It reads them now. This also fills in speech numbers that were 0 in 133 older quests. No other value of them changed.
- What the data says, what is inferred and what is a local choice: [Test Arena](../docs/systems/test-arena.md).

## Verification

- Automatic, on the merge with main 1ee91f4, all passed: 973 agent tests (all that need no data or database), 15 of the persistence crate, 28 of the data crate and 194 of the protocol, and both `full_schedule` tests, each alone.
- With the client archives: both arena maps, monsters and levels, the trap skills, the items with a berserk level, the quest routes, every further quest from offer to reward, the tomb and the Donwhang cave.
- They cover success, failure, death, surviving, refusals, full bag, abandoning, a lost connection, a new login, two players in separate copies, and one level update for the others nearby. The spawn of another player has the level too.
- Did not run: the tests that need a database, among them the new column in a real transaction. The rest of the tests that need data was not repeated on this branch.
- Official client: not tested. The steps are in the document.
- Rust client: not tested. It needs the shared crates of this revision for `30DF`.

## Next

- Apply the migration and restart the agent.
- Test with the official client. Most uncertain: whether the client lets a player use the quest items (bell, traps, energy, crystals), and whether the soldiers are a fair fight.
