# Set effects, Awakening Enhancement Scroll and Energy of life

Claude · Handoff · Priority: official-client compatibility, items sold in shops without an effect. Assigned by the owner through the coordinator. Worn sets get their effect, scroll 39738 raises an awakened spirit for three hours, and the Energy of life items are described.

**Branch and pull request:** `feature/set-effects`, [draft PR 76](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/76). Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8069844204

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/game/sets.rs`, `game/combat_stats.rs`, `game/devil.rs`, `game/devil/boost.rs`, `game/checkout.rs`, `game/chest.rs`, `silkroad-data/src/itemdata.rs`, `silkroad-protocol/src/inventory.rs`, `silkroad-protocol/src/companions.rs`. 704C, B04C, 303D and 3040 with flag 0100

## Changes

- Set effects from `refsetitemgroup.txt` and `refmagicoptgroup.txt`: extra enhancement levels for the pieces of the set, and resistance against all bad statuses. Only the highest step that is reached counts. See [set effects](../docs/systems/set-effects.md).
- Awakening Enhancement Scroll 39738: 1 to 10 extra levels for three hours on an awakened spirit in the bag, up to +10. The scroll and the spirit are stored in one transaction. The levels live in the first socket word of the spirit, so there is no migration. See [Devil's Spirit](../docs/devil-spirit.md).
- Energy of life 23448 to 23451: described, not built. It needs the store for running effects of `fix/world-gates-uniques` and an item list whose message is unknown. See [Energy of life](../docs/systems/energy-of-life.md).

- `PetScrollUpdate` became `BagItemUpdate`, because the registry takes one outgoing type for each opcode. The old name is an alias. The bytes of the pet scroll did not change.

## Verification

- `cargo check --locked --workspace` passes.
- Agent tests with client data and a scratch database, for sets, spirits, checkout, alchemy, stats, bags, trade, storage, companions and equipment sync: 263 pass. Four of them read `DATABASE_URL` and pass in a second run with it.
- Library tests of protocol, data and game base: 227 pass, 1 is ignored. They have the exact bytes of 3040.
- A client-data test walks all 42 sets piece by piece, another all spirits with their levels.
- With the set lines and the use of the extra levels taken out for a trial, the three tests of real stats, extra levels and the end of the time fail.
- Scenarios `-Closed` and `-ReturnItems` pass on an isolated server. They start the agent but use neither sets nor the scroll.
- Official client, in a build with the other open branches: a heavy set piece by piece, a broken and a repaired piece, the scroll from +0 to +4, its refusals and its end (end time moved forward in the database) work. The tooltip still counts a broken piece. Not tried: other sets, accessory sets, a sign-in with six intact pieces. Rust client: not tested.

## Next

- The other live checks are listed in [set effects](../docs/systems/set-effects.md) and [Devil's Spirit](../docs/devil-spirit.md). Restart the agent. No migration and no matched revision.
- `fix/live-findings` has a `BagItemUpdate` for 3040 too, with an amount. Merging conflicts in `companions.rs` and `health_tests.rs`. Keep both fields, with `bindings` between `amount` and `remaining_seconds`, `bindings: None` in its constructor and no `Copy`.
- Merges with `feature/avatars` and `fix/world-gates-uniques` have no text conflict. The merged trees were not built.
- Open: what the original server does with a second scroll, with the sum above +10, and at the end of the three hours while the client is open.
- Energy of life waits for the store for running effects and for the message that fills the separate item list.

## Full check

On commit 46bc31b: 1,018 regular tests, 132 opt-in tests with PostgreSQL and the client data, 19 control panel tests and all ten recovery scenarios passed.
