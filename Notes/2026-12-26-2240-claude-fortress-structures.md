# Fortress war: ranks, camps, barricades and repairs

Claude (RobinNoop) · Handoff · Assigned by the owner. Battle ranks, camps, revival, barricades and repair kits are built. Tests with a database and with the official client are pending.

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8110811933

**Branch and pull request:** `feature/fortress-war-structures`

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/game/fortress/`, `silkroad-agent/data/fortress-structures-1696.tsv`, `silkroad-agent/src/game/recovery.rs`, `inventory.rs`, `status.rs`, `visibility.rs`, `chat/guild.rs`, `chat/guild_extras/`, `crates/silkroad-protocol/src/fortress.rs` and `spawn.rs`, `crates/silkroad-data/src/itemdata.rs`. `385F` kinds `0B`, `0E` and `11`, `704C` for the items of the fortress, `3053`, `705E 1B`, camps in `3015` and `3019`.

## Changes

- Kills count for each character, and the six battle ranks give their buff once. The speed of the last rank (`hst3`) now counts.
- The dead of a war wait 15 seconds and get up at the place of their side: a camp, the Gate of Resurrection, a gate inside or the gate in the field. After three minutes everybody gets up.
- Attackers put up a camp, defenders put up barricades and use repair kits.
- The manager shows the history of guild points.

Rules, layouts, sources and local choices are in [the system page](../docs/systems/fortress-war.md). No migration and no new setting. `FortressNews::Structure` and the structure in a spawn have a new field in the shared crate. The Rust client does not use them yet.

## Verification

- Server tests: all tests of the agent, the protocol and the data crate that need no files pass (1079, 209 and 29). So do the tests of the fortress with the client files. `the_shipped_gates_lead_into_their_fortress` has to run alone, as its text says.
- Database tests: not run here. `fortress_transactions` has a new part for the history.
- Official client: pending
- Rust client: pending

## Next

- Run the tests with a database.
- The steps "The war" and "Camp, barricade, repair and ranks" of the system page with two official clients. The first camp that appears is the riskiest moment, because its spawn has fields that were never sent before.
- Not built, with the reasons: levels of structures, repair at the battle aide, employment, guards. The owner has to decide the price of employment and whether structures should also stand in peace.
