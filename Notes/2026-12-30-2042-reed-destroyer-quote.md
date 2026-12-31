# Classic Dismantle across equipment degrees

Reed (Marsh) · Handoff · Priority 4 · Alchemy · Stages 1–3 · Server only · `fix/destroyer-rondo-quote` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8242103786)

Compare the official Dismantle quote with Destroyer Rondo charges for ordinary weapons above D1, including a split supply. Verify the saved inventory and reconnect. Earlier checks covered a Copper Sword with one Rondo. Correct the cost in classic Dismantle (0x7157) and its shared explicit reagent path. Leave reward yields and advanced dismantling unchanged. No Rust client work.

## Verification

The official local 1.711 client quoted 1 for the Bloody Sharp Sword (D3, item 77) and 458 for the Reaper Ghost Sword (D11, item 101). The original server spent 3 and 11. After logout, 5,388 of the original 5,402 Destroyer Rondos remained. The seven quotes for items 77, 79, 83, 92, 97, 100 and 101 were 1, 2, 8, 87, 281, 414 and 458. All match `1 + floor(base item price / 20,000)`.

For the exact price boundary, the 500,000-gold Lord’s Sword (4028) quoted 26. Cancelling left all seven swords and 572 Destroyer Rondos in PostgreSQL after logout.

On the patched local server open Y → Dismantle with stacks of 2, 200 and 370 Destroyer Rondos. Confirm swords 77, 101, 4028 and 92 in sequence. The client’s quotes of 1, 458, 26 and 87 matched the debits. Balances went from 572 to 571, 113, 87 and zero. The client showed the same 108 elements in 16 stacks and three untouched swords after reconnect. PostgreSQL matched all expected items after each logout. Removed the test accounts, characters and items and restored the shared agent.

The same display issue as #274 can leave a consumed sword selected when an element fills its old slot. Switching tabs cleared the selection. This change covers charges only. The locked offline agent build and workspace check passed. Agent, protocol and persistence tests passed (1,836 passed, 379 ignored), including price boundaries, split payment and rollback one Rondo short.

Deploy by restarting the agent. No migration or packet changes. Stock 1.696 remains unverified. Rust client work is deferred.
