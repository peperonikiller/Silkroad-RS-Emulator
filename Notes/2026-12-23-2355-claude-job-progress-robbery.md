# Job experience and robbery

Claude · Handoff · Priority 1, server first. Trading gives job experience, and thieves can rob transports.

**Branch and pull request:** `rs/jobs`, for `feature/remaining-systems`

**Matching work in the other repository:** none. The spawn data of goods and quest items on the ground has a new text field

**Files and packets:** `game/jobs`, `game/companions` (`raid.rs`, `cargo.rs`, `commands.rs`, `store.rs`), `game/free_pvp.rs`, `game/contest.rs`, `game/drop.rs`, `game/target.rs`, `game/visibility.rs`, `agent/system.rs`, `world/mod.rs`, the protocol modules `jobs`, `spawn` and `world`. 3541, 7533 and B533 actions 4 to 8, 3015 for items, B045, 3057, B034

## Changes

- Sold goods give job experience in the same transaction (`job_progress`). Investment and target trade are refused with the texts of the client.
- Hunters and thieves in outfits are opponents outside towns (`job_robbery`). A destroyed transport drops its goods. Another transport can load them. Thieves have a buyer of their own.
- The server places the trade merchants, because the client's position file has none of them.
- Quest items on the ground were sent without the owner text that the client reads. This is corrected.
- After a review: the selection reply B045 for a transport was 8 bytes short. The menu options are now sent, all zero. Every item of type 3.3.9 counts as a quest item, whatever its last number is. The data has only number 1.

Rules, addresses, local choices and open decisions are in `docs/systems/jobs.md`.

## Verification

- `silkroad-agent`: 458 tests passed, 83 ignored, with the features `player-exchange` and `riding-horses`. `silkroad-protocol` with `v657`: 167 passed. `cargo check` for the agent with all targets passed. The `full_schedule` tests passed with the local media archive, and so did the tests of the job tables, the goods, the scrolls and the places of the merchants.
- Transport death, logout, two players at one drop, and a sale during a loss are tested with every outcome of the database: stored, rolled back and unknown. The database itself was not used. The SQL for the experience of a sale is only in an ignored test.
- Nothing was tried with the official client or the Rust client.

## Next

- Run steps 9 to 14 of the test script in `docs/systems/jobs.md` with the official client. A restart is needed. There is no new migration.
- Run the two ignored database tests of `game::companions` and `game::jobs` with a migrated development database.
- The owner decides about the open questions at the end of that file.
