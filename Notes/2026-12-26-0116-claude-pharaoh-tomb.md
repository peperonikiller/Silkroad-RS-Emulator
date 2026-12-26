# Pharaoh's Tomb and its quests

Claude (RobinNoop) · Handoff · Roadmap: official-client compatibility, quests. Assigned by the owner. Party copies of the Pharaoh's Tomb and the quests that need them. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8086130737).

**Branch and pull request:** `feature/pharaoh-tomb`

**Matching work in the other repository:** none yet. The Rust client needs the shared crates of this revision, because `B045` of building 25593 has a new block. It also needs the notice `300C` kind `0C1B` for the text about the depth.

**Files and packets:** `game/instance`, `world/spawning.rs`, `game/player_activity.rs`, `game/target.rs`, `game/quest.rs`, `game/more_quests*`, `tools/{more_quests,quest_coverage,unoffered_quests}.py`; `game/fortress/tests.rs`; `7045`, `B045`, `705A`, `B05A`, `300C` kind `0C1B`

## Changes

- Three depths of the tomb as copies for a party: building in the Valley of Kings, leader first, level 100, two entries a day, gates out, 25 nests and 5 gods, warnings and end. Page: `docs/systems/pharaoh-tomb.md`. Switch: `pharaoh-tomb`.
- `B045` of the building has the entries left today for each depth. It is sent when the database has answered.
- Nests work in copies. Players in a copy no longer wake monsters in the open world or in another copy.
- 27 quests are offered (540 to 551, 574 to 578, 585 to 589, 598 to 602). 24 more have rules (643 to 666), but their chain starts after the closed Test Arena quests.
- Elites count for quests if their own data makes them elites. The gods' quests ask for a party that shares experience and items.
- 552 to 558 are quests of the temple shrines, not of the tomb. The index says so now.
- No migration and no change of the SQL data.

## Verification

- Tests with the local 1.696 archives for instances, quests, spawning, caves, recovery, visibility and config: 156 passed, 3 failed. Two of the three need a test database (`entries_are_counted_per_day_and_battlefield`, `stack_split_database_...`). The third counted the switches and was corrected. It passed in the next run without archives and database (62 agent and 26 protocol tests).
- The data test walks all three maps from the arrival to every nest, god and gate out.
- `cargo test --test dungeon` of the protocol: 4 passed. `cargo check` of the agent: no errors.
- After the new block in `B045`: 193 agent and 36 protocol tests passed, with exact bytes, a slow and a lost database, walking away, closing and double clicks. `the_shipped_gates_lead_into_their_fortress` and the two data tests passed with the archives. The database test `entries_are_counted_per_day_and_battlefield` now also checks that the numbers fall for one character only. It passed in the full run.
- `python tools/more_quests.py PATH_TO_TEXTDATA --check` and `python tools/quest_coverage.py PATH_TO_TEXTDATA`: 733 available, 24 behind a locked chain, 491 without a rule.
- Full run on 46949dc, with main up to #103 and #104: 1,298 and 212 agent and crate tests, 19 control panel tests and all 12 recovery scenarios passed.
- Official client: not run. Rust client: not run.

## Next

- Restart with the new build. Then the seven steps in `docs/systems/pharaoh-tomb.md`.
- Owner: open 643 to 666 without the Test Arena? It is the table `AFTER` in `tools/more_quests.py` and a new run of the generator.
- Owner: is 120 minutes right?
