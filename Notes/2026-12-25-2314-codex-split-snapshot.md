# Guard backpack splits against stale item attributes

Codex · In progress · Priority 1, stages 1–2. Check the saved source before splitting a stack.

**Branch and pull request** `fix/split-item-snapshot` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8085312028) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1)

**Matching work in the other repository** None. Server only.

**Files and packets** `docs/equipment-moves.md`, `silkroad-agent/src/game/inventory.rs`, `silkroad-agent/src/game/stack_split.rs`. Backpack splits on `7034/00`.

## Changes

A split used to check only the item ID, count and a normalized variance. It could accept changed attributes and insert default options into the new stack. The single SQL statement now checks the saved consumable against the bag, distinguishes a missing variance from zero, and copies the saved attributes into the new slot. Zero and absent durability remain valid on consumables. No packet changes.

## Verification

On 70c07e3, start with ten consumables in bag slot 17. Change the saved upgrade to one after the server loads the stack. Split three into empty slot 19. The original transaction stored the split. Expect rejection with all ten still in slot 17. This is a controlled stale snapshot. The non-default option values in the tests are synthetic.

Patched server and PostgreSQL checks in progress. Live official-client verification pending. Rust client outside scope.

## Next

In official iSRO 1.696, split three of ten potions into an empty slot and reconnect. Verify seven and three, merge back to ten and reconnect again. Repeat the controlled stale case on a disposable server and check for a refusal and unchanged count.
