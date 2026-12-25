# Gates, bosses, logout and experience scrolls

Claude · In progress · Assigned by the owner, official-client priority, before the live check. Fix nine defects of an audit against the 1.696 client.

**Branch and pull request:** `fix/world-gates-uniques`, no pull request yet. [Claim on the contributor board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8060660069)

**Matching work in the other repository:** none

**Files and packets:** `game/recovery.rs`, `caves.rs`, `unique.rs`, `spawn.rs`, `logout.rs`, `boosters.rs`, `exp.rs`, `cmd/mod.rs`, `login/charselect.rs`, `teleport.rs` and `itemdata.rs` in `silkroad-data`. `B05A`, `300C`, `B005`, `B04C`, `3206`, `325F`, `3261`

## Changes

- Gates answer with the text that fits: distance, gold, level, transport, job suit. See [caves](../docs/systems/caves.md).
- The temple gates want the suit of their side.
- Ferries, airships and tunnels take a trade transport along. Town gates still refuse it.
- The notice of a unique kill also comes when the killer has left, and names the alias of a player in a job outfit.
- The generals of the tomb and Apis return on the timer of the uniques.
- `/target` no longer stops the server when the target has just left.
- A failed restore at the character selection is answered as a restore.
- Logout takes a minute with a job outfit and trade goods, and is refused during a fight. See [jobs](../docs/systems/jobs.md).
- Experience, skill experience and resurrection scrolls work. See [boosters](../docs/systems/boosters.md).

### After the live test

A dead player used scroll 3782 and nothing happened. The input filter in `input/system.rs` dropped every item use of a dead player before `boosters.rs` saw it. It now lets a resurrection scroll through, if one is really in that slot. The client sends slot with the high bit, the item word and no more. New tests send the exact bytes through the filter to the payment, and check that only a paid scroll raises the player. After this change 560 agent tests passed. Using the scroll while dead has to be tried again in the official client. Refused scrolls are logged at info level as `704C scroll refused` with the code and the length of the rest.

## Verification

- `cargo check --locked --workspace`: passed.
- On top of `ca9c9a0` (PR 57). Agent, targeted: 268 passed, 0 failed, with the client data and a disposable database (gates, caves, uniques, logout, boosters, inventory, jobs, companions, crafting, events, login, party, spawning). The library tests of `silkroad-data` and `silkroad-protocol` passed.
- All 64 migrations apply to an empty database.
- Scenarios `-Closed` and `-MonsterSync`: passed. `-CityTravel` did not run, its `routes.csv` is not on this PC.
- Not run: the full suites.
- Official client: pending. Rust client: not tested.

## Next

- Live check with the official client, steps in the linked pages.
- Migration `20261230120000_character_boosters.sql`, then a restart of the agent.
