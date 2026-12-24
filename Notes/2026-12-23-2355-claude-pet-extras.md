# Pet health, revival, fellow pet research and item coupons

Claude · Handoff · Assigned by the owner as part of the remaining systems. Kits, cures, death and revival for pets, and what fellow pets need.

**Branch and pull request:** `rs/pets`, merged through `feature/remaining-systems`

**Matching work in the other repository:** none yet. The Rust client must read the levels of 3057 by the same rule, `STATES_WITH_LEVEL` in `silkroad-protocol`

**Files and packets:** `silkroad-agent/src/game/companions/`, single lines in `agent/goal.rs`, `agent/system.rs`, `game/inventory.rs` and `schema.rs`. 704C, B04C, 3057, 30BF, 3040, B070.

## Changes

- A monster can turn to the attack pet that hurts it. The pet has health, states and a death.
- HP kits, cures and Grass of life work through one transaction with the pet.
- 7421, 7425, 7427, 7547, 725A, 70C7, 70C0 and 715F stay unhandled. The layouts and the missing parts are in [companions](../docs/systems/companions.md).
- 715F, 758A, 758B and 7591 turned out not to be pet requests.
- A logout or a crash cannot bring a hurt or dead pet back healthy, and a used kit keeps its effect. The last write of a player who leaves waits for the answer to the kit.
- 3057 carries a level only for the state bits in `017FEFC0` (reader `009E0C60`). Before, the server sent one for every state, for players, monsters and pets.
- 7591 trades coupons at Gori, in `silkroad-agent/src/game/item_exchange/`. 758A and 758B stay unhandled. See [item-exchange](../docs/systems/item-exchange.md).

## Verification

The unit tests of the companions and the packet tests ran. Official client: pending. Rust client: not touched. The test that stores a pet needs a database and did not run.

## Next

For the coupons, follow the last list in [item-exchange](../docs/systems/item-exchange.md). For the states, let a monster burn and stun a character at once and look at the icons.

Apply `20261229000004_pet_health.sql` and restart the agent. Then follow the last list of the test script in [companions](../docs/systems/companions.md). The owner should confirm the local choices there: full health after revival, no loss of experience and no recovery without items.
