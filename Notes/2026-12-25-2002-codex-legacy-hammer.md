# Keep legacy repair hammers usable at checkout

Codex · In progress · Roadmap priority 1, stages 1–3. Check the repair hammer transaction with a legacy zero-durability consumable and preserve exact equipment validation.

**Branch and pull request** `fix/legacy-hammer-checkout` · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8081965702)

**Matching client work** None. Server only.

**Files and packets** Silkroad-RS-Emulator only. Reserving the character_items comparison in game/checkout.rs, portable hammer cases in checkout_tests.rs and docs/npc-merchants.md. Leaving the receipt and booster/Spirit changes in #66 and #76 to their integration review. Separate from #52 player exchange and #86 ground drops.

## Changes

Check the repair hammer transaction with a legacy zero-durability consumable and preserve exact equipment validation.

## Verification

Pending iSRO 1.696 comparison and PostgreSQL regression.

## Next

Check the hammer, damaged gear, gold and reconnect state.
