# Fellow pets

Claude (RobinNoop) · Handoff · Fellow pets can be called, grow, fight, wear gear and be ridden. Tests pass, the official client has not been tried.

**Branch and pull request:** `feature/fellow-pets`, not pushed. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8087552937)

**Matching work in the other repository:** none. The Rust client would need the packets below.

**Files and packets:** `game/companions/fellow/` (new), small edits in the other files of `game/companions`, `game/damage.rs`, `game/mounts.rs`, `config.rs`, `silkroad-protocol` (`fellow.rs` new, `spawn.rs`, `mounts.rs`, `companions.rs`, `inventory.rs`), `silkroad-data` item and skill data, one migration. 30C8 kind 9, 30C9 kinds 2, 8 and 9, 30CA, 70C5 operation 13, 7034 kinds 49 and 50, 704C, 7421, 7425, 7427, 7547.

**What changed:** see [fellow pets](../docs/systems/fellow-pets.md) for the evidence, the local choices and what is not built.

**Migration and restart:** `20261231000100_fellow_pets.sql` adds one table. The new `fellow-pets` switch is on by default and needs `companions`. Old servers ignore the table.

**Checks:** all 96 companions tests passed with the client data and a disposable PostgreSQL that had every migration applied to an empty database. Three of them use the database, one is new. Both `full_schedule` tests passed. The whole suite was not run.

**Still open:**

- The ten steps for the official client at the end of the page, with two players.
- The meaning of columns 8 and 9 of `chargrowdata.txt`, and the original combat formulas.
