# Cure pills for players

Claude · Handoff · Assigned by the owner's overnight run, official-client compatibility. Universal Pills, Purification Pills and abnormal state potions end a player's own states.

**Branch and pull request:** `fix/cure-pills`, [draft PR 69](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/69)

**Matching work in the other repository:** none. The Rust client gets the two new item timers through `silkroad_data::itemdata::reuse_with_status`.

**Files and packets:** `game/cures.rs` (new), `game/inventory.rs`, `game/status.rs`, `game/companions/health.rs`, `silkroad-data/src/itemdata.rs`. 704C and B04C keep their layout. 30D2 and 3057 are not changed.

## Changes

- Using a cure was refused with `1803` for players. It now ends states, and one item is taken only if at least one ends. The rules and their evidence are in [the cures page](../docs/systems/cures.md).
- Freezing, frostbite, shock, burn and poison now carry the strength from the skill data. Before, they carried the skill's own level, so the smallest pill ended everything. This also makes the cures of attack pets as strict as their page says. The level of an imbue's state is no longer always 1.
- The reuse time is 20 seconds for Purification Pills and 2 seconds for abnormal state potions. It was 1 second for both.
- A healthy player reads "The item cannot be used at the moment." (`187A`). Battle Nostrum is left to pull request 61.

## Verification

- `cargo check --locked --workspace` and the build of all bins and examples pass.
- Again after merging main `cb3ff4c` (with #60): 1,041 regular tests, 135 opt-in tests, 19 control panel tests and all ten recovery scenarios pass
- On main `ca9c9a0`: 1,028 regular tests, 128 opt-in tests with PostgreSQL and the client data, 19 control panel tests and all ten recovery scenarios passed. Four of them hit a time limit on a busy PC in the first run and passed when repeated. Every cure record was used against all 25 states one below, at and one above its strength.
- `Test-Recovery1696.ps1 -ReturnItems` passes. It now also uses a Universal Pill without a state, by hand and as an automatic use, and reads the kept number back from the database. A successful cure is not part of it: the probe has no reproducible way to give a player a state.

In the official client only a needless pill was tried, before it had its text: it is kept. A cure of a real state is still to be tested, because the client of a player closed four times after a fire or ice hit. Pull request 60 probably fixes that. The Rust client was not run.

## Next

- Live check with the official client, steps in [the cures page](../docs/systems/cures.md).
- No migration. The agent needs a restart.
