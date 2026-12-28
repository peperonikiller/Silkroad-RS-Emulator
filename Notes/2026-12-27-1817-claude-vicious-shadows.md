# Dungeon of Vicious Shadows

Claude · Handoff · Assigned by the project owner. Build the party dungeon of the 1.696 client on the existing engine for copies of a map.

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8133002635

**Branch and pull request:** `feature/vicious-shadows`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/173

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/game/{instance/,checkout.rs,party.rs,target.rs}`, `silkroad-agent/src/{config.rs,world/}`, `crates/silkroad-protocol/src/dungeon.rs`, `configs/{cluster,loot}`, `docs/systems/`. Packets `766A`, `B66A`, `366A`, `705A`, `B05A`.

## Changes

- The dungeon is a new part of the engine in `game/instance/`: `shadows.rs`. Entry, copies, exits and the clean-up are the existing ones.
- A ticket is taken by the ordinary checkout (`Receipt::Ticket`). A paid entry that fails stays open for that character until the server stops.
- `366A` has kind 14 and the kinds 21 and 22 now. Kind 14 is the name of the player and the reference ID of the monster, read in the client.
- Nobody leaves the party or is put out of it inside. The way back to the town ends the membership.
- Switch `vicious-shadows`, area `BOSS_DUNGEON`, drops in `configs/loot/vicious-shadows.ron`. No migration.
- Rules, evidence and local choices: [the page of the dungeon](../docs/systems/vicious-shadows.md).

## Verification

- The full local check passed (`ALL PASSED`): 1560 and 296 tests, and the runtime fixtures. One test compares the map, places, tickets, level and drops with the 1.696 archives.
- Not run by that check: two seasonal tests that need a newer Media.pk2, one that needs a prepared GM character, and 7 portal test files without npm packages.
- The tests answer for the database when a ticket is taken. The transaction itself is the shared one with its own tests.
- Official client: not tested. Rust client: not tested, it does not have this dungeon.

## Next

- Restart the agent. A server with an own `region_bind_assoc.toml` needs `BOSS_DUNGEON = 1`, and one with an own loot folder needs the new file.
- Follow the test at the end of the page with the official client. Check the places of the slave and the bosses, and the window after a loading screen.
- The owner decides where tickets come from and whether the drops are right.
