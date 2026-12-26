# Allow storage transfers of consumables saved with zero durability

Codex · Handoff · Priority 1, stage 2 verified against PostgreSQL. Stage 3 pending.

**Branch and pull request** `fix/storage-legacy-consumables` · [Draft #93](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/93) · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8085311750) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1)

**Matching work in the other repository** None. Server only.

**Files and packets** `docs/inventory-travel-1696.md`, `silkroad-agent/src/game/checkout.rs`, `silkroad-agent/src/game/storage_checkout.rs`, `silkroad-agent/src/game/storage_checkout_tests.rs`. Personal and guild storage moves on `7034`.

## Changes

The storage transaction compared a saved zero directly with the missing durability of a loaded consumable. Both personal and guild storage now use the same item and row-count checks as the backpack. Only consumables accept zero as missing durability. Equipment still distinguishes broken, worn and full. No fee or packet changes.

## Verification

On 70c07e3, use 1.696 Media item 4, three units in personal storage slot 63 with saved durability zero, an empty bag slot 17 and 100,000 gold. Withdraw all three. The original server failed the commit check on the unchanged row. Expect one stack in slot 17, no copy in storage and no gold change. The test constructs the legacy value directly. Its frequency in existing storage is unknown.

Tested server `a2222c4` based on `70c07e3`. The PostgreSQL regression saved three potions in slot 17, emptied slot 63 and kept 100,000 gold. A duplicate, changed count, positive consumable durability and changed equipment condition all stopped the transfer. The `storage_items` filter passed 10 tests. The chest, guild storage and legacy filters passed 18, including one overlapping test (27 distinct).

The locked workspace check, agent build and `cargo test --locked -p silkroad-agent -p silkroad-protocol -p silkroad-agent-persistence --lib --bins` passed (1,070 enabled tests). The standalone loopback agent started against a freshly migrated disposable database, reported accepting with zero sessions, and shut down cleanly.

Official iSRO 1.696 and live reconnect pending. Rust client outside this server-only assignment.

## Next

In official iSRO 1.696, repeat the withdrawal at a storage NPC on a disposable character, reopen the chest and reconnect. Compare the bag, chest and gold. Repeat in guild storage with an authorized member. No migration or matched client build. Restart the updated agent when idle to deploy.
