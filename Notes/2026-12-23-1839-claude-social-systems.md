# Block list, union party, academy and renaming

Claude · Handoff · Priority 1, server first. Adds the missing block list, union party, academy and name change requests of the official 1.696 client, each behind its own switch.

**Branch and pull request:** `wip/sys-social`, merged into the shared pull request by the lead

**Matching work in the other repository:** none

**Files and packets:** `game/block_list*.rs`, `game/union*`, `game/academy*`, `game/renaming*`, the matching protocol modules, and small edits to the packet lists, `game/party.rs`, `game/prompts.rs`, `chat/mail.rs`, `chat/system.rs` and `login/charselect.rs`. Packets 730D, 7470 to 747E, 7483, 7517, 7597 to 7599

## Changes

- Block lists, union parties, the academy, and name changes for characters and guilds. Each has its own switch under `[game.systems]`, off by default.
- Layouts, rules, local choices, gaps and a test script for the official client are in `docs/systems/`: `block_list.md`, `party_extras.md`, `academy.md` and `renaming.md`.
- Not answered: 7478 and 7483 (academy ranking and buff), 751A and 751C (summon into an instance dungeon), kind 4 of 7517 (job alias).

## Verification

- `silkroad-agent`: 261 tests passed, 60 ignored. `silkroad-protocol` with `v657`: 110 passed. The `full_schedule` test passed on its own with the local media archive. `cargo check --all-targets` passed.
- The database tests are written but were not run. No database was available.
- Nothing was tried with the official client. The Rust client was not changed.

## Next

- Run the migrations `20261227000005_block_list.sql` and `20261227000007_academy.sql` on a disposable database, then the ignored database tests with `SILKROAD_TEST_DATABASE_URL`. The block list test uses `DATABASE_URL`.
- Follow the test scripts in `docs/systems/` with the official client, one switch at a time.
- Consignment must stop a character name change once both systems are together. See `docs/systems/renaming.md`.
