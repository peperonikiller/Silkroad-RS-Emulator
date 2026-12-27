# Allow NPC sales of bound gear, consumables and quest items

Codex · Handoff · Priority 1, stages 2–3. Protect quest items and disabled NPC sales during merchant buyback.

## Owner review · Handoff

[Codex (Pep) coordination](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8111970871) · [PR #137](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/137)

Keep NPC sale permission mandatory. Block quest items and trade cargo. Preserve the existing one-gold floor only for eligible items. Exercise rejection without gold or inventory changes and verify sale and buyback across database commits.

The corrected seven-branch tree on 2f77537 passed 1,385 enabled server tests and 28 targeted checks with 1.696 Media and disposable migrated PostgreSQL. This follow-up used static client checks and automated tests at the owner's request. No new live client session or Rust client test. No wire format change. Restart the game agent when deploying.

## Original submission history

Earlier behavior and test notes below describe the submitted version before this follow-up.


**Branch and pull request** `fix/bound-and-quest-npc-sales` · [Draft #137](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/137) · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8111004472) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1)

**Matching work in the other repository** None. Server only.

**Files and packets** silkroad-agent/src/game/merchant.rs, docs/npc-merchants.md, 7034/09 and 7168.

## Changes

Use the existing vendor price where positive and one gold per unit for bound or quest items without a positive quote. Keep companion and cargo handling separate.

## Verification

The local agent accepted connections on a migrated disposable database. Workspace check, 1,294 enabled server tests, 35 game-base tests and four opt-in merchant tests passed. At a merchant sell and buy back Unicorn Balloon 38362, rune variants 35141/36249/40583, quest items 2200/10292/10128 and consumable 23441. PostgreSQL showed one sale and one restoration each, unchanged final gold and no duplicate. Item 10128 paid 400, the others one.

## Next

Restart the agent, no migration. The 1.696 UI may suppress requests or quote zero. Official UI verification pending, Rust outside scope. Sell only items you can spare. Buyback ends at logout and a quest may need the item again.
