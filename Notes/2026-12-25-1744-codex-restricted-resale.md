# Match NPC resale and buyback for repair-invalid weapons

Codex · Handoff · Roadmap priority 1, stages 1–3. Compare the 1.696 one-gold quote for an item with MATTR_NOT_REPARABLE with the server credit and buyback charge. Separate from repair eligibility in #79.

**Branch and pull request** `fix/restricted-resale` · [Draft #80](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/80) · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8079318694)

**Matching client work** None. Server only.

**Files and packets** silkroad-agent/src/game/merchant.rs, alchemy/stones.rs, merchant tests and docs/npc-merchants.md. Sale 7034/09 and buyback 7168.

## Changes

Check the existing sale restrictions and base vendor price first. For sellable equipment with MATTR_NOT_REPARABLE, credit one gold and record that amount for buyback. Leave ordinary equipment, consumable stacks and other magic options on their existing pricing path. No change to repair eligibility, packet layout or database schema.

## Verification

On server cb3ff4c in official iSRO 1.696, open Balbardo's shop with 9,832 gold and two +2 Sagittarius Long Swords (10775), both variance zero and durability seven. Only the sword in slot 34 has option 65 with value 1. The restricted sword's sale and buyback confirmations each showed one gold. The wallet rose to 10,259 and fell to 9,832, a 427 gold difference both ways. The ordinary sword in slot 35 correctly quoted and settled at 427. PostgreSQL agreed with the wallet.

On d877547, the same 1.696 sale changed the wallet from 9,832 to 9,833 and buyback restored 9,832. The control went to 10,259 and back to 9,832. Both dialogs and the saved wallet matched at every step. A fresh 1.696 launch and PostgreSQL both showed 9,832 gold and both +2 swords at durability seven in their original slots. Only slot 34 retained option 65.

Passed `cargo check --locked --workspace`, the locked agent, persistence and protocol suite (893 passed, 124 ignored) and 19 focused tests using the 1.696 archive and disposable PostgreSQL. Coverage includes duplicate requests, missing or zero sale prices, six-sale rollback and retry, and restoring the original item after buyback. Server only. No Rust client changes or tests.

## Next

Restart the agent after deployment. Independent of server draft #79, which handles repairs. No migration or client change. The live comparison covers one sword model. Other equipment carrying the same option uses the same rule. Honor repair charges remain unverified.
