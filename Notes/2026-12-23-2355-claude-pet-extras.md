# Pet health, revival, fellow pet research and item coupons

Claude · Handoff · Assigned by the owner as part of the remaining systems. Kits, cures, death and revival for pets, and what fellow pets need.

**Branch and pull request:** `rs/pets`, merged through `feature/remaining-systems`

**Matching work in the other repository:** none yet. The Rust client must read the levels of 3057 by the same rule, `STATES_WITH_LEVEL` in `silkroad-protocol`

**Files and packets:** `silkroad-agent/src/game/companions/`, single lines in `agent/goal.rs`, `agent/system.rs`, `game/inventory.rs` and `schema.rs`. 704C, B04C, 3057, 30BF, 3040, B070.

## Changes

- The health, death, HP kits and revival of attack pets come from pull request 29. Our own version of them was dropped, with its migration `20261229000004_pet_health.sql`.
- `pet_extras` adds states after a monster's hit, cures, and kits for transports. Each item and its bag are one transaction.
- The item word of 704C is compared without its four flag bits in the companions, with `ItemUseRequest::is_for`. Answers repeat the whole word. `guild_extras/recall.rs`, `guild_crests/mod.rs`, `crafting/scroll.rs`, `events/balloon.rs` and the reverse scroll, hammer and horse parts of `game/inventory.rs` still compare all bits.
- 7421, 7425, 7427, 7547, 725A, 70C7, 70C0 and 715F stay unhandled. The layouts and the missing parts are in [companions](../docs/systems/companions.md).
- 715F, 758A, 758B and 7591 turned out not to be pet requests.
- A logout or a crash cannot bring a hurt or dead pet back healthy. Every wound is queued in its own frame, and nothing hurts a pet while a kit is on its way.
- 3057 carries a level only for the state bits in `017FEFC0` (reader `009E0C60`). Before, the server sent one for every state, for players, monsters and pets.
- 7591 trades coupons at Gori, in `silkroad-agent/src/game/item_exchange/`. 758A and 758B stay unhandled. See [item-exchange](../docs/systems/item-exchange.md).

## Verification

The unit tests of the companions and the packet tests ran. Official client: pending. Rust client: not touched. The test that stores a pet needs a database and did not run.

## Next

For the coupons, follow the last list in [item-exchange](../docs/systems/item-exchange.md). For the states, let a monster burn and stun a character at once and look at the icons.

Apply `20261227000019_pet_health.sql` and restart the agent. A development database that ran our dropped migration `20261229000004` already has the column `hp`, so the new one fails there. Reset it or repair it by hand. Then follow the last list of the test script in [companions](../docs/systems/companions.md). The owner should confirm the local choices there: full health after revival and no loss of experience.
