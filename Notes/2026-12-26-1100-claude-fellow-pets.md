# Fellow pets

Claude (RobinNoop) · Handoff · Fellow pets can be called, grow, fight, wear gear and be ridden. Tests pass, the official client has not been tried.

**Branch and pull request:** `feature/fellow-pets`. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8087552937)

**Matching work in the other repository:** none. The Rust client would need the packets below.

**Files and packets:** `game/companions/fellow/` (new), small edits in the other files of `game/companions`, `game/damage.rs`, `game/mounts.rs`, `config.rs`, `silkroad-protocol` (`fellow.rs` new, `spawn.rs`, `mounts.rs`, `companions.rs`, `inventory.rs`), `silkroad-data` item and skill data, one migration. 30C8 kind 9, 30C9 kinds 2, 8 and 9, 30CA, 70C5 operation 13, 7034 kinds 49 and 50, 704C, 7421, 7425, 7427, 7547.

**What changed:** see [fellow pets](../docs/systems/fellow-pets.md) for the evidence, the local choices and what is not built.

**Migration and restart:** `20261231000100_fellow_pets.sql` adds one table. The new `fellow-pets` switch is on by default and needs `companions`. Old servers ignore the table.

**Review:** seven faults were found in a review and fixed. Recalled skill points could be overwritten by a save. A recall or another reason to disappear left a rider on a missing pet. A pet could be mounted in dungeons and copies of maps. A ridden pet counted as a job transport. A pet at its last level stored no skill points. A pet without its row in `character_fellows` started again at level 1. An evolution could draw a number reserved for called transports. Also new: the level rule after a login, the check of the bag of an evolved pet, and an attack of the pet ends the stealth of its master. The tests for the recall, the last level, the missing row, the login and stealth were seen failing before the fix. The one for the ride with a second player stopped earlier for a fault of its own, so its checks for disappearing pets, copies of maps and job transports were only seen passing. The number range has only a test of its limits, and the bag check has none.

**Checks:** all 104 companions tests passed with the client data and a disposable PostgreSQL with every migration applied to an empty database, on top of main `1ee91f4`. So did the tests for stealth (27), mounts, config, damage, persistence, spawn and visibility, and both `full_schedule` tests alone. Of 28 tests with "action" in the name 6 failed, all because they need a database variable that was not set.

**Full run** at `0b00b32`, on main `34b0dc6`: 1,327 regular tests and 228 with PostgreSQL passed, and all 12 scripted play scenarios. Not run there, both came with main: `gm_is_limited_to_the_selected_slot` (needs a prepared GM character) and three portal test files (npm packages not installed).

**Still open:**

- The ten steps for the official client at the end of the page, with two players.
- The meaning of columns 8 and 9 of `chargrowdata.txt`, and the original combat formulas.
