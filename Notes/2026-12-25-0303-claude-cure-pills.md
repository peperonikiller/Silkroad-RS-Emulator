# Cure items and curing skills for players

Claude · In progress · Assigned by the owner's overnight run, official-client compatibility. Universal Pills, Purification Pills and abnormal state potions end a player's own states.

**Branch and pull request:** `fix/cure-pills`. Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8060614828

**Matching work in the other repository:** none. The Rust client gets the two new item timers through `silkroad_data::itemdata::reuse_with_status`.

**Files and packets:** `game/cures.rs` (new), `game/inventory.rs`, `game/status.rs`, `game/companions/health.rs`, `game/support.rs`, `game/action.rs`, `game/instance/data.rs`, `silkroad-data/src/itemdata.rs`. 704C and B04C keep their layout. 30D2 and 3057 are not changed.

## Changes

- Using a cure was refused with `1803` for players. It now ends states, and one item is taken only if at least one ends. The rules and their evidence are in [the cures page](../docs/systems/cures.md).
- Freezing, frostbite, shock, burn and poison now carry the strength from the skill data. Before, they carried the skill's own level, so the smallest pill ended everything. This also makes the cures of attack pets as strict as their page says. The level of an imbue's state is no longer always 1.
- The reuse time is 20 seconds for Purification Pills and 2 seconds for abnormal state potions. It was 1 second for both.
- Burn takes its damage from the third number of its record. The strength was averaged into it: 40 instead of 20 at mastery level 20, 130 instead of 80 at level 80.
- The curing skills of both races and the Socket Stone of Liberation end states by the same rule and leave no icon. Fire Shield no longer ends every state.
- Battle Nostrum 39746 works inside a Battlefield of Infinity and is refused elsewhere, see [the battlefield page](../docs/systems/battlefield-of-infinity.md).

## Verification

- `cargo check --locked --workspace` and the build of all bins and examples pass.
- All `game::` tests with client data, in one process: 590 passed, 43 failed. 39 of the failures need a database that was not given. `packed_quest_routes` needs a local server config. Three (`the_shipped_gates_lead_into_their_fortress`, `a_full_bag_changes_nothing`, `giving_up_takes_every_item_back`) pass when each runs alone; the cause was not looked into.
- The tests of cures, skills, burn and Battle Nostrum all pass. Every cure item was used against all 25 states below, at and above its strength, and every curing rank of the players against its limits.
- `silkroad-data` 26, `silkroad-game-base` 31 and `silkroad-definitions` 1 passed.
- `Test-Recovery1696.ps1 -ReturnItems` passes. It now also uses a Universal Pill without a state, by hand and as an automatic use, and reads the kept number back from the database. A successful cure is not part of it: the probe has no reproducible way to give a player a state.

The official client and the Rust client were not run.

## Next

- Live check with the official client, steps in [the cures page](../docs/systems/cures.md).
- No migration. The agent needs a restart.
