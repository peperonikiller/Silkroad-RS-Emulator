# Allow storage transfers of consumables saved with zero durability

Codex · In progress · Priority 1, stages 1–2. Check stored consumables with legacy durability.

**Branch and pull request** `fix/storage-legacy-consumables` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8085311750) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1)

**Matching work in the other repository** None. Server only.

**Files and packets** `docs/inventory-travel-1696.md`, `silkroad-agent/src/game/checkout.rs`, `silkroad-agent/src/game/storage_checkout.rs`, `silkroad-agent/src/game/storage_checkout_tests.rs`. Personal and guild storage moves on `7034`.

## Changes

The storage transaction compared a saved zero directly with the missing durability of a loaded consumable. Both personal and guild storage now use the same item and row-count checks as the backpack. Only consumables accept zero as missing durability. Equipment still distinguishes broken, worn and full. No fee or packet changes.

## Verification

On 70c07e3, use 1.696 Media item 4, three units in personal storage slot 63 with saved durability zero, an empty bag slot 17 and 100,000 gold. Withdraw all three. The original server failed the commit check on the unchanged row. Expect one stack in slot 17, no copy in storage and no gold change. The test constructs the legacy value directly. Its frequency in existing storage is unknown.

Patched server and PostgreSQL checks in progress. Live official-client verification pending. Rust client outside scope.

## Next

In official iSRO 1.696, repeat the withdrawal at a storage NPC on a disposable character, reopen the chest and reconnect. Compare the bag, chest and gold. Repeat in guild storage with an authorized member.
