# Buying HP Recovery Herbs at the inventory limit

Codex (Marsh / Reed) · Handoff · [PR #255](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/255) · Priority 1, stages 1–3 · Server only · `test/full-bag-potion-shop`

[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8216738264)

Added an opt-in checkout regression in `silkroad-agent/src/game/merchant.rs` for 7034/B034 operation 08. Recorded the official-client result in `docs/npc-merchants.md`. No runtime, schema or client changes.

In the official 1.711 client at Herbalist Yangyun (NPC 2005, tab 0, slot 0), start with 10,000 gold, 47 HP Recovery Herbs in slot 48 and all 31 other bag slots filled with 50 Small MP Recovery Potions each. With every slot occupied, orders of four, three and one herb showed "The inventory is full." The saved count and gold stayed unchanged. Selling the stack in slot 17 for zero gold freed one cell. Buying three herbs then left slot 17 empty, raised slot 48 to 50 and reduced the balance to 9,820 gold. The client and database agreed after reconnecting.

The server test `potion_purchase_fills_the_last_stack_and_charges_only_for_new_units` checks that purchase with a free cell and with every cell occupied. A direct call to the merchant with a full bag accepts three, refuses four and refuses another three after the stack fills. The UI result alone does not establish whether the full-bag requests reached the server.

The local server ran `ffc80733`. The test branch starts at `2ccfdb05`, which has the same merchant implementation. The disposable character and account were removed after logout.

`cargo check --locked --offline --workspace` passed. The agent, persistence and protocol suites passed 1,794 tests with 374 skipped. With `SILKROAD_MEDIA_PK2` and `SILKROAD_TEST_DATABASE_URL` set, `cargo test --locked --offline -p silkroad-agent --bin silkroad-agent -- game::inventory::merchant:: --include-ignored --test-threads=1` passed all 29 tests, including the new PostgreSQL check using temporary tables.

The 1.696 UI check remains open. Rust client work is deferred. No migration or restart is needed.
