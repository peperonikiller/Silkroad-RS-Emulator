# Allow NPC sales of bound gear, consumables and quest items

Codex · Handoff · Priority 1, stage 2. Allow NPC sales of bound gear, consumables and quest items

**Branch and pull request** `fix/bound-and-quest-npc-sales` · [Draft #137](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/137) · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8111004472) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1)

**Matching work in the other repository** None. Server only.

**Files and packets** silkroad-agent/src/game/merchant.rs, docs/npc-merchants.md, 7034/09 and 7168.

## Changes

Use the existing vendor price where positive and one gold per unit for bound or quest items without a positive quote. Keep companion and cargo handling separate.

## Verification

The local agent accepted connections on a migrated disposable database. Workspace check, 1,294 enabled server tests, 35 game-base tests and four opt-in merchant tests passed. At a merchant sell and buy back Unicorn Balloon 38362, rune variants 35141/36249/40583, quest items 2200/10292/10128 and consumable 23441. PostgreSQL showed one sale and one restoration each, unchanged final gold and no duplicate. Item 10128 paid 400, the others one.

## Next

Restart the agent, no migration. The 1.696 UI may suppress requests or quote zero. Official UI verification pending, Rust outside scope. Sell only items you can spare. Buyback ends at logout and a quest may need the item again.
