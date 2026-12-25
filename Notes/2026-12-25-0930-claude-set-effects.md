# Set effects, Awakening Enhancement Scroll and Energy of life

Claude · In progress · Priority: official-client compatibility, items sold in shops without an effect. Assigned by the owner through the coordinator. Worn sets get their effect, scroll 39738 raises an awakened spirit for three hours, and the Energy of life items are described.

**Branch and pull request:** `feature/set-effects`, no pull request yet. Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8069844204

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/game/sets.rs`, `game/combat_stats.rs`, `game/devil.rs`, `game/devil/boost.rs`, `game/checkout.rs`, `game/chest.rs`, `silkroad-data/src/itemdata.rs`, `silkroad-protocol/src/inventory.rs`. 704C, B04C, 303D and 3040 with flag 0100

## Changes

- Set effects from `refsetitemgroup.txt` and `refmagicoptgroup.txt`: extra enhancement levels for the pieces of the set, and resistance against all bad statuses. Only the highest step that is reached counts. See [set effects](../docs/systems/set-effects.md).

## Verification

Pending.

## Next

Pending.
