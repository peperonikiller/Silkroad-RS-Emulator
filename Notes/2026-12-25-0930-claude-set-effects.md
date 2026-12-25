# Set effects, Awakening Enhancement Scroll and Energy of life

Claude · In progress · Priority: official-client compatibility, items sold in shops without an effect. Assigned by the owner through the coordinator. Worn sets get their effect, scroll 39738 raises an awakened spirit for three hours, and the Energy of life items are described.

**Branch and pull request:** `feature/set-effects`, no pull request yet. Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8069844204

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/game/sets.rs`, `game/combat_stats.rs`, `game/devil.rs`, `game/devil/boost.rs`, `game/checkout.rs`, `game/chest.rs`, `silkroad-data/src/itemdata.rs`, `silkroad-protocol/src/inventory.rs`. 704C, B04C, 303D and 3040 with flag 0100

## Changes

- Set effects from `refsetitemgroup.txt` and `refmagicoptgroup.txt`: extra enhancement levels for the pieces of the set, and resistance against all bad statuses. Only the highest step that is reached counts. See [set effects](../docs/systems/set-effects.md).
- Awakening Enhancement Scroll 39738: 1 to 10 extra levels for three hours on an awakened spirit in the bag, up to +10. The scroll and the spirit are stored in one transaction. The levels live in the first socket word of the spirit, so there is no migration. See [Devil's Spirit](../docs/devil-spirit.md).
- Energy of life 23448 to 23451: described, not built. It needs the store for running effects of `fix/world-gates-uniques` and an item list whose message is unknown. See [Energy of life](../docs/systems/energy-of-life.md).

## Verification

Pending.

## Next

Pending.
