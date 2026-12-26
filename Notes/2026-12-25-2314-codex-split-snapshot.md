# Guard backpack splits against stale item attributes

Codex · Handoff · Priority 1, stage 2 verified against PostgreSQL. Stage 3 pending.

**Branch and pull request** `fix/split-item-snapshot` · [Draft #94](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/94) · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8085312028) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1)

**Matching work in the other repository** None. Server only.

**Files and packets** `docs/equipment-moves.md`, `silkroad-agent/src/game/inventory.rs`, `silkroad-agent/src/game/stack_split.rs`. Backpack splits on `7034/00`.

## Changes

A split used to check only the item ID, count and a normalized variance. It could accept changed attributes and insert default options into the new stack. The single SQL statement now checks the saved consumable against the bag, distinguishes a missing variance from zero, and copies the saved attributes into the new slot. Zero and absent durability remain valid on consumables. No packet changes.

## Verification

On 70c07e3, start with ten consumables in bag slot 17. Change the saved upgrade to one after the server loads the stack. Split three into empty slot 19. The original transaction stored the split. Expect rejection with all ten still in slot 17. This is a controlled stale snapshot. The non-default option values in the tests are synthetic.

Tested server `42a01ce` based on `70c07e3`. The PostgreSQL regression refused changed attributes, an occupied destination and a duplicate. An independent rollback-only run of the statement on the migrated schema saved seven and three, preserved all tested attributes and kept 100,000 gold. Six agent split tests passed including interrupted writes. Both game-base and protocol `bag_split` tests passed with the agent’s `silkroad-protocol/v657` feature. A standalone protocol run without that feature could not compile its existing spawn and pet tests.

The locked workspace check, agent build and `cargo test --locked -p silkroad-agent -p silkroad-protocol -p silkroad-agent-persistence --lib --bins` passed (1,070 enabled tests). The standalone loopback agent started against a freshly migrated disposable database, reported accepting with zero sessions, and shut down cleanly.

Official iSRO 1.696 and live reconnect pending. Rust client outside this server-only assignment.

## Next

In official iSRO 1.696, split three of ten potions into an empty slot and reconnect. Verify seven and three, merge back to ten and reconnect again. Repeat the controlled stale case on a disposable server and check for a refusal and unchanged count. No migration or matched client build. Restart the updated agent when idle to deploy.
