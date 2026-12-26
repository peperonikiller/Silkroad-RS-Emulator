# Keep legacy repair hammers usable at checkout

Codex · Handoff · Roadmap priority 1, stages 1–3. Check the repair hammer transaction with a legacy zero-durability consumable and preserve exact equipment validation.

**Branch and pull request** `fix/legacy-hammer-checkout` · [Draft #87](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/87) · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8081965702)

**Matching client work** None. Server only.

**Files and packets** Silkroad-RS-Emulator only. Reserving the character_items comparison in game/checkout.rs, portable hammer cases in checkout_tests.rs and docs/npc-merchants.md. Leaving the receipt and booster/Spirit changes in #66 and #76 to their integration review. Separate from #52 player exchange and #86 ground drops.

## Changes

Character inventory checkout retains the expected item type alongside the saved fields. For consumables only, a legacy zero durability compares equal to the absent field used at login. Equipment still distinguishes broken from full. The row count, stack size, slot and other item fields still have to match. This check is shared by transactions that touch the bag. Vault and exchange comparisons are unchanged.

## Verification

On `6c89c2f`, a disposable iSRO 1.696 character had three Portable Repair Hammers (3784), a +2 Sagittarius Long Sword at 7/47 and 9,832 gold. Before sign-in I set only the stack’s saved durability to zero to reproduce the older console grant format. Right-clicking the stack and confirming disconnected the client. The agent requested a reload. PostgreSQL retained all three hammers, the original wear and gold.

On `53b9859`, confirming the same hammer kept the session open. The stack fell from three to two, the +2 sword reached 47/47 and gold stayed at 9,832. The repair-invalid sword stayed at 7/235. The Honor weapon with one repair left used it and the exhausted one stayed damaged. Repeating the action showed “No item needs repairing” and consumed nothing. A fresh 1.696 launch and PostgreSQL both confirmed the stack, sword and gold.

`portable_repair_packed_transaction` timed out waiting for settlement on the old code. All 43 focused checkout, merchant and portable repair tests passed after the fix, including rollback, duplicate requests and strict equipment checks. `cargo check --locked --workspace` passed with existing warnings. Locked lib and bin suites for agent, protocol, agent-persistence, game-base and data passed with 958 tests, 131 ignored and no failures.

## Next

Restart the agent after deployment. No migration, packet change or matched client build required. Live coverage was the portable hammer interaction. Other checkout paths had automated coverage. Rust client testing was outside this server-only task.
