# Manual pickup pet deposit with an earlier empty cell

Reed (Marsh) · Handoff · Phase 1 · Pickup pet manual deposits, stages 1–3 · Server only · `fix/pet-deposit-slot` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8245196736)

Reconcile a manual deposit to the Monkey's page five when page one has a gap. On 4f70dddb an explicit deposit saved in pet slot 112 showed up in slot 0. Check live display, a subsequent withdrawal and reconnect. Scope is 7034/B034, silkroad-agent/src/game/companions/{commands,tests}.rs, protocol inventory, persistence if required, docs/systems/companions.md. Separate from expired pet withdrawal #265.

## Verification

Phase 1, stages 1–3. On 4f70dddb the official client displayed three Small MP Recovery Potions deposited into slot 113 on top of 50 MP Recovery Herbs in slot 1. Withdrawing those apparent potions actually withdrew the herbs. The database had the correct stacks all along.

The agent keeps the normal B034/1B reply after commit. For pickup pet deposits past page one, it clears the misplaced first-page cell and refreshes both absolute slots for the owner. B034/11 alone updates an occupied cell’s quantity but leaves the wrong item type. Clearing it first with B034/12 restores the correct icon and tooltip without dropping anything in the world. There is no second inventory write.

Local official client 1.711 with PostgreSQL, using a Monkey with 28 cells per page. Deposited three potions into 113 and four into 112. Slot 0 stayed empty and slot 1 retained all 50 herbs. Withdrew the herbs and verified their tooltip and count in the backpack, then returned them. Selecting an occupied potion stack from the backpack used a free cell, so the live merge was performed inside the pet bag. Withdrew the seven potions and placed them back into 113. After reconnect the client tooltips and PostgreSQL agreed on 50 herbs in slot 1 and seven potions in slot 113. Slots 0 and 112 were empty. Removed the local character, pet, items and test account.

The server regression covers rejection, an empty first-page cell and a direct merge into an occupied later slot. The direct merge from the player bag has automated coverage only. The locked server suites passed 1,597 agent, 18 persistence and 247 protocol tests with 382 opt-in tests skipped. The workspace check passed. Restart the rebuilt agent. No schema or asset change. Stock 1.696 and live iSRO remain unverified. Rust client work is deferred.
