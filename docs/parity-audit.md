# Server parity inventory

Source snapshot [19f933ff](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/ROADMAP.md). The scan counts all 1504 tracked files, including migrations, data and notes. It found 100 review markers. The 85 scenarios below are a first manual selection. File counts, keyword hits and test declarations do not establish gameplay coverage.

At level 140, the quest index marks 1245 of 1248 records available. Live completion, rewards and eligibility still require comparison.

Rebuild with `node tools/parity-audit.mjs` after advancing the baseline in `tools/smc/parity-catalog.mjs`. Use `--check` to check this report. Saved admin reviews stay on the host.

## Scenarios

Source links point to the nearest service even for missing actions. The admin panel tracks subsequent tests, evidence and assignments.

### 1 · Core gameplay and stability

| Check | Scope | Baseline | Next comparison |
| --- | --- | --- | --- |
| [Launcher updates](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-gateway/src/patch.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/launcher-updates.md) | Start with a fresh 1.696 copy. Compare each offered version, interrupted download and final login. |
| [Login and character selection](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/login/charselect.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/official-login-and-movement.md) | Create both origins. Check roster, rejected names and world entry after reconnect. |
| [Movement and region crossings](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/movement.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/official-login-and-movement.md) | Compare positions from two windows at the Jangan gate, Hotan stairs and a region seam. |
| [Spawns and visibility](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/visibility.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/official-message-review.md) | Record a moving monster entering view and turning. Compare with the other observer. |
| [Return scrolls and travel](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/reverse.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/inventory-travel-1696.md) | Compare interrupted returns, Devil Spirit on arrival and the saved reverse destination. |
| [Logout and lost connections](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/logout.rs) | Level 140 | [Partial](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/jobs.md) | Test town and field disconnects, delayed reconnect and planned shutdown with a loaded transport. Check cargo and death independently. |
| [Inventory and storage](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/storage_checkout_tests.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/equipment-moves.md) | Fill page one. Check auto-deposit, stack merges, full storage refusal and slots after reconnect. |
| [Equipment restrictions](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/equipment.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/equipment-moves.md) | Check both rings, off-hand, European mastery boundaries and broken gear bonuses. |
| [Repair and buyback](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/merchant.rs) | Level 140 | [Tested](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/npc-merchants.md) | Compare the iSRO quote with gold charged, intact gear, six sales and the buyback list after login. |
| [Two-player exchange](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/exchange.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/player-trading.md) | Exchange a bow and gold, cancel once and disconnect during confirmation. Check both inventories. |
| [Mounts and riding](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/mounts.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/riding-horses.md) | Observe a second rider across a region boundary and after dismissing or reconnecting. |
| [Pet pickup, feeding and revival](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/companions/manage.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/companions.md) | Check pet bag capacity, hunger and revival. Compare follow spacing with two pets. |
| [Pet threat and monster targeting](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/hostility.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/companions.md) | Alternate owner and pet damage, taunt and use stealth. Measure target handoffs and the attacker cap. |
| [Damage and critical hits](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/damage.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/skill-parity.md) | Compare physical and magical hits against the same armor with controlled buffs and criticals. |
| [Skill timing and effects](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/attack.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/skill-parity.md) | Check range after cast start, impact timing, interruptions and status stacking on both screens. |
| [Skills and mastery points](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/mastery.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/skill-parity.md) | Compare level caps, rejected upgrades, point costs and skill recall after login. |
| [Potion timing and natural recovery](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/potion.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/auto-potion.md) | Compare recovery ticks, grain swaps and shared cooldowns on both origins. |
| [Death and resurrection](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/death.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/death.md) | Measure EXP loss, resurrection choices and buffs after a town return. |
| [Party EXP and skill EXP](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/exp.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/party-proximity.md) | Compare equal and individual sharing near the range boundary, including an absent member. |
| [Levels and stat points](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/stats.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/leveling-estimate.md) | Check a level-up, STR and INT allocation and saved HP, MP and points. |
| [Saving and recovery](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/progress_checkout.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/player-trading.md) | Interrupt an isolated save and confirm rollback, reconnect and a single grant on retry. |

### 2 · Economy and items

| Check | Scope | Baseline | Next comparison |
| --- | --- | --- | --- |
| [World drops and rarity](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/loot.rs) | Level 140 | [Partial](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/loot-tables.md) | Compare drop groups by monster and degree. Keep sampled rates separate from confirmed assignments. |
| [Boss rewards](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/loot_audit.rs) | Level 140 | [Partial](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/unique-drop-audit.md) | Check Roc, Medusa, Forgotten World and Temple exceptions separately from world drops. |
| [Loot protection](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/public_drop.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/monster-rewards.md) | Time when a second character can pick up protected gold and an item. |
| [NPC prices and purchases](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/world/shop.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/npc-merchants.md) | Compare purchase price, currency, stack limits and full-bag rejection. |
| [Reinforcement and failure](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/alchemy/reinforce.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/alchemy.md) | Time the progress bar and record success and failure costs, plus level and protection effects. |
| [Magic stones and attributes](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/alchemy/stones.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/alchemy.md) | Compare changed options, unchanged options and reagent consumption. |
| [Socket alchemy](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/alchemy/sockets.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/alchemy.md) | Compare slot limits, matching stones, removal and saved socket effects. |
| [Dismantling and processing](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/alchemy/processing.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/alchemy.md) | Check output types, counts and inventory space when processing a stack. |
| [Crafting and recipes](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/crafting/mod.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/crafting.md) | Check recipes, overflow refusal, job requirements and material consumption. |
| [Stalls and search](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/stall/mod.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/stalls.md) | Compare listing, purchase, stale listings and seller disconnect with two accounts. |
| [Consignment market](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/consignment/mod.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/consignment.md) | Compare fees, listing expiry and proceeds after reconnecting. |
| [Gori and job exchanges](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/jobs/tickets.rs) | Level 140 | [Partial](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/jobs.md) | Compare both sealed rune and four ticket choices at Gori. Confirm other towns before changing storage keepers. |
| [Job gear and rune odds](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/alchemy/reinforce.rs) | Level 140 | [Partial](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/jobs.md) | Check failure at +0 and +1. Current equal exchange weights need independent evidence. |
| [Gemstone appraisal](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/item_exchange/mod.rs) | Level 140 | [Missing](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/item-exchange.md) | Identify the NPC and accepted stone, then verify the gold quote and payout before enabling. |
| [Equipment and coupon exchanges](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/item_exchange/mod.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/item-exchange.md) | Compare Exchange All, choice of equipment type and inventory refusal. |

### 3 · World and quests

| Check | Scope | Baseline | Next comparison |
| --- | --- | --- | --- |
| [Town NPCs and menus](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/world/data.rs) | Level 140 | [Partial](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/jangan-menus.md) | Walk each town and compare NPC positions, headings, available services and option order. |
| [Monster populations](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/world/spawning.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/monster-rewards.md) | Compare spawn groups, roaming radius and repopulation after a field empties. |
| [Unique fights and kill credit](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/unique.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/unique-drop-audit.md) | Compare spawn notices and party damage credit through death, return and a full reset. |
| [Quest chains and prerequisites](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/quest.rs) | Level 140 | [Partial](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/npc-quests.md) | Replay eligible chains for both origins through hand-in. Distinguish level gates and missing objectives. |
| [Daily quests and resets](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/lamp_quests.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/genie.md) | Compare hunt brackets, reset time, quest items and duplicate hand-ins. |
| [Jangan Cave and floor changes](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/caves.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/caves.md) | Check gates, stairs, floor identity and relogging below ground. |
| [Forgotten World](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/instance/forgotten.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/forgotten-world.md) | Check entry restrictions, treasure drops, talismans, timers and re-entry. |
| [Job Temple and standings](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/egypt_temple/mod.rs) | Level 140 | [Partial](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/egypt-temple.md) | Compare job restrictions, standings refresh, six bosses and coin payouts on deployed main. |
| [Pharaoh’s Tomb](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/instance/tomb.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/pharaoh-tomb.md) | Replay each difficulty. Check gates, boss order and independent party rewards. |
| [Dungeon of Vicious Shadows](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/instance/shadows.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/vicious-shadows.md) | Check the minimum party, ticket consumption and expiry during a fight. |
| [White Viper finale](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/white_viper_tests.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/white-viper.md) | Replay the final encounter and check quest completion after reconnect. |
| [Jupiter Temple](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/instance/temple.rs) | Level 140 | [Partial](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/jupiter-temple.md) | Check hall and hideout doors, portal notices, extra tickets and drops at levels 111–120. |
| [Arabia and Baghdad](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/instance/arabia.rs) | Level 140 | [Partial](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/arabia-dungeon.md) | Check field access, instance gates and Kalia progression through levels 121–130. |
| [Sky Temple](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/late_areas.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/sky-temple.md) | Check the Ice Temple gate at 125, the other gates at 131 and quest progression through 140. |

### 4 · Multiplayer and competition

| Check | Scope | Baseline | Next comparison |
| --- | --- | --- | --- |
| [Party matching](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/party.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/party-basics.md) | Check level filters, invite expiry and leader disconnect with two clients. |
| [Chat and whispers](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/chat/guild.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/global-chat.md) | Check channels, recipients, blocked users and global scroll consumption. |
| [Mail and attachments](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/chat/mail.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/personal-mail-1696.md) | Compare send, expiry and double collection from two characters. |
| [Guild roles and storage](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/guild_storage_tests.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/guild-roles.md) | Compare rank changes, permission loss during withdrawal and saved balances. |
| [Unions and guild wars](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/union/mod.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/guild-wars.md) | Check invitations, voting, war timers and both sides after surrender. |
| [Academy and Honor](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/academy/mod.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/academy.md) | Check graduation, ranking refresh, points and Honor shop purchases. |
| [Hunter and Thief careers](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/jobs/progress.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/jobs.md) | Compare aliases, EXP, promotion requirements and career changes. |
| [Specialty goods and target trade](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/jobs/sack.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/jobs.md) | Check bag capacity, registration, ferry crossings and restricted gates with cargo. |
| [Consignment caravans](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/jobs/caravans.rs) | Level 140 | [Partial](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/jobs.md) | Check convoy visibility, shield changes and attack effects from both factions. |
| [PvP and death penalties](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/free_pvp.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/free-pvp.md) | Check capes, kill penalties, safe zones and return after death. |
| [Fortress War](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/fortress/war.rs) | Level 140 | [Partial](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/fortress-war.md) | Replay registration to settlement. Verify contribution scrolls and heart and command post skills. |
| [Fortress tower climbing](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/fortress/towers.rs) | Level 140 | [Missing](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/fortress-war.md) | Record entering and exiting an upgraded tower and what other players see. |
| [Battle Arena](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/arena/field.rs) | Level 140 | [Partial](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/battle-arena.md) | Check ghost rules, monster waves and coins by mode, team size and outcome. |
| [Survival Arena](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/arena/desk.rs) | Level 140 | [Partial](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/survival-arena.md) | Check solo and party windows, previous results and the title shop. |
| [Capture the Flag match](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/arena/flag.rs) | Level 140 | [Partial](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/capture-the-flag.md) | Record start delay, key drop, flag reset, resurrection and where the reward arrives. |
| [Capture the Flag presents](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/events/talk.rs) | Level 140 | [Missing](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/capture-the-flag.md) | Identify award conditions and actual prize. Distinguish trophy 23353 from registration ticket 23354. |
| [Styria Clash](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/arena/styria.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/styria.md) | Check faction minimums, protected areas, interrupted channels, comeback buffs and rewards. |

### 5 · Events and services

| Check | Scope | Baseline | Next comparison |
| --- | --- | --- | --- |
| [Snow Flake exchange](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/events/seasonal.rs) | Level 140 | [Partial](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/seasonal-events.md) | Confirm the missing-item reply, reward distribution and which actions advance the goal. |
| [Snow Flake counter](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/events/seasonal.rs) | Level 140 | [Missing](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/seasonal-events.md) | Compare initial progress, threshold, refresh and reset. The local portal already counts contributions. |
| [Winter weather](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/weather.rs) | Level 140 | [Partial](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/weather.md) | Check seasonal snow separately from regional weather and time its start and end. |
| [GM’s Gift Box](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/events/talk.rs) | Level 140 | [Missing](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/events.md) | Identify the eligible box variant, refusal and payout. |
| [Special Gift Box](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/events/talk.rs) | Level 140 | [Missing](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/events.md) | Verify item 43784 eligibility and reward before enabling. |
| [Balloon Carnival](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/events/balloon.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/balloon-event.md) | Verify hourly claims, rubber drops, failures and exchange expiry. |
| [Homeless Genie](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/events/genie.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/genie.md) | Compare the no-lamp dialogue, multiple lamp types and level restrictions. |
| [Achievements and titles](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/titles/mod.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/titles.md) | Check selected title on a second client and after reconnect. Verify non-title achievements separately. |
| [Attendance rewards](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/attendance.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/attendance.md) | Compare daily reset, missed days and a second character on the same account. |
| [Magic POP draws](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/magic_pop.rs) | Level 140 | [Implemented](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/item-exchange.md) | Check prize and consolation coupon persistence and inventory refusal. |
| [Premium benefits](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/boosters.rs) | Level 140 | [Partial](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/boosters.md) | Compare activation, conflicting tickets and expiration across logout. |
| [F10 Item Mall](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/mall_expansion.rs) | Deferred | [Partial](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/silk-mall.md) | Deferred until the owner provides the final walkthrough. Preserve current behavior. |
| [Web and offline hunts](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/tools/smc/community/botting.mjs) | Custom | [Custom](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/web-hunting.md) | Keep portal controls independent of baseline progression. Check session stop reasons. |
| [Rusty the Rat](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/tools/rusty_rat.py) | Custom | [Custom](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/rusty-rat.md) | Keep custom NPC content separate from official town comparisons. |
| [Administration and scheduling](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/tools/smc/server.mjs) | Custom | [Custom](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/admin-operations.md) | Verify operator access, audit logs and restart safety in isolation. |

### 6 · Full progression

| Check | Scope | Baseline | Next comparison |
| --- | --- | --- | --- |
| [Chinese progression to 140](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/starter_gear.rs) | Level 140 | [Partial](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/leveling-estimate.md) | Play from creation through level 140 at reference rates. Record blocked quests and gear gaps without GM help. |
| [European progression to 140](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/race_quest_tests.rs) | Level 140 | [Partial](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/leveling-estimate.md) | Repeat on a European character including group play, class equipment and promotion gates. |
| [Endgame progression and level cap](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/late_areas.rs) | Level 140 | [Partial](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/jupiter.md) | Check the 110→111, 120→121 and 130→131 transitions. Compare the local 255,015,336,983,235 XP requirement at 139→140 with live iSRO. Test XP, SP and stat points after a kill and quest hand-in at cap. Reconnect and check the saved values. |

## Initial comparison notes

These observations narrow the next test. They do not verify the full interaction.

- **Repair and buyback** · Isolated sale, duplicate refusal, single repair, Repair All and reconnect passed. See the repair review and issue 1. [Local test note](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/Notes/2026-12-24-0008-codex-repair-review.md)
- **Gori and job exchanges** · Live international server, Dec 30, 2026. Client build unconfirmed. Hotan Gori showed six job options. Auisan showed no rune options. Rusty routes these to commerce and storage NPCs.
- **Capture the Flag presents** · Live international server, Dec 30, 2026. Client build unconfirmed. So-Ok asked for 10 tickets separately from match registration. No reward was collected.
- **Snow Flake exchange** · Live international server, Dec 30, 2026. Client build unconfirmed. So-Ok requested ten Snow Flakes. The missing-item response referenced the Christmas party.
- **Snow Flake counter** · Live international server, Dec 30, 2026. Client build unconfirmed. The counter went from 48,382 to 49,072 of 54,082 and persisted from Hotan to Donwhang. The goal formula is unknown.
- **Winter weather** · Live international server, Dec 30, 2026. Client build unconfirmed. Snow was visible in both Hotan and Donwhang.
- **GM’s Gift Box** · Live international server, Dec 30, 2026. Client build unconfirmed. So-Ok listed a separate GM’s Gift Box option.
- **Special Gift Box** · Live international server, Dec 30, 2026. Client build unconfirmed. So-Ok listed Special Gift Box separately from the GM box.
- **Achievements and titles** · Live international server, Dec 30, 2026. Client build unconfirmed. Four available achievements, one equippable title. Big Spender required 100 million gold spent.

## Inventory by component

| Component | Files | Test declarations | Review markers |
| --- | ---: | ---: | ---: |
| .cargo | 1 | 0 | 0 |
| .sqlx | 26 | 0 | 0 |
| Notes | 289 | 0 | 0 |
| Repository root | 13 | 0 | 0 |
| agent/agent | 13 | 63 | 0 |
| agent/chat | 38 | 142 | 0 |
| agent/cmd | 2 | 3 | 0 |
| agent/comp | 16 | 5 | 0 |
| agent/event | 1 | 0 | 0 |
| agent/game | 386 | 1600 | 5 |
| agent/input | 3 | 6 | 0 |
| agent/login | 9 | 24 | 0 |
| agent/mall | 4 | 1 | 0 |
| agent/management | 7 | 1 | 0 |
| agent/net | 3 | 3 | 0 |
| agent/persistence | 5 | 11 | 0 |
| agent/population | 3 | 9 | 1 |
| agent/root | 10 | 20 | 0 |
| agent/sync | 5 | 9 | 2 |
| agent/world | 7 | 14 | 0 |
| config-templates | 6 | 0 | 0 |
| configs | 13 | 0 | 0 |
| docs | 118 | 0 | 84 |
| migrations | 96 | 0 | 0 |
| scripts | 4 | 0 | 0 |
| silkroad-agent | 28 | 6 | 0 |
| silkroad-agent-persistence | 10 | 18 | 0 |
| silkroad-base-protocol | 2 | 0 | 0 |
| silkroad-cluster-proto | 6 | 9 | 0 |
| silkroad-data | 19 | 32 | 0 |
| silkroad-definitions | 6 | 1 | 0 |
| silkroad-game-base | 14 | 41 | 2 |
| silkroad-gameserver | 8 | 6 | 0 |
| silkroad-gateway | 16 | 14 | 0 |
| silkroad-gateway-protocol | 2 | 4 | 0 |
| silkroad-launcher | 4 | 5 | 0 |
| silkroad-loot | 16 | 50 | 0 |
| silkroad-migrate | 2 | 0 | 0 |
| silkroad-navmesh | 12 | 24 | 0 |
| silkroad-packet-display | 6 | 38 | 0 |
| silkroad-protocol | 82 | 296 | 4 |
| silkroad-rpc | 2 | 0 | 0 |
| silkroad-shard | 6 | 3 | 0 |
| silkroad-smc | 5 | 1 | 0 |
| silkroad-starter-gear | 6 | 19 | 0 |
| skrillax-server | 6 | 12 | 0 |
| tools/launcher-patcher | 38 | 12 | 0 |
| tools/loader | 1 | 0 | 0 |
| tools/multi-client | 17 | 21 | 0 |
| tools/recovery | 2 | 0 | 0 |
| tools/scripts | 18 | 0 | 2 |
| tools/server | 1 | 0 | 0 |
| tools/smc | 91 | 71 | 0 |

## Review markers

Inspect TODOs, unfinished code and documentation headings for local choices or open questions. Recheck current main before treating a marker as an open defect.

- [crates/silkroad-game-base/src/changes.rs line 7](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/crates/silkroad-game-base/src/changes.rs#L7)
- [crates/silkroad-game-base/src/inventory.rs line 531](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/crates/silkroad-game-base/src/inventory.rs#L531)
- [crates/silkroad-protocol/src/inventory.rs line 617](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/crates/silkroad-protocol/src/inventory.rs#L617)
- [crates/silkroad-protocol/src/inventory.rs line 622](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/crates/silkroad-protocol/src/inventory.rs#L622)
- [crates/silkroad-protocol/src/skill.rs line 42](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/crates/silkroad-protocol/src/skill.rs#L42)
- [crates/silkroad-protocol/src/world.rs line 127](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/crates/silkroad-protocol/src/world.rs#L127)
- [docs/parity-audit.md line 202](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/parity-audit.md#L202)
- [docs/systems/academy.md line 122](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/academy.md#L122)
- [docs/systems/announcements.md line 30](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/announcements.md#L30)
- [docs/systems/arabia-dungeon.md line 66](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/arabia-dungeon.md#L66)
- [docs/systems/arabia.md line 42](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/arabia.md#L42)
- [docs/systems/avatar-options.md line 73](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/avatar-options.md#L73)
- [docs/systems/avatar-options.md line 79](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/avatar-options.md#L79)
- [docs/systems/avatar-options.md line 84](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/avatar-options.md#L84)
- [docs/systems/balloon-event.md line 58](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/balloon-event.md#L58)
- [docs/systems/balloon-event.md line 65](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/balloon-event.md#L65)
- [docs/systems/battle-arena.md line 137](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/battle-arena.md#L137)
- [docs/systems/battle-arena.md line 152](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/battle-arena.md#L152)
- [docs/systems/battle-arena.md line 160](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/battle-arena.md#L160)
- [docs/systems/battlefield-of-infinity.md line 130](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/battlefield-of-infinity.md#L130)
- [docs/systems/battlefield-of-infinity.md line 150](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/battlefield-of-infinity.md#L150)
- [docs/systems/block_list.md line 35](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/block_list.md#L35)
- [docs/systems/block_list.md line 40](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/block_list.md#L40)
- [docs/systems/capture-the-flag.md line 72](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/capture-the-flag.md#L72)
- [docs/systems/capture-the-flag.md line 82](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/capture-the-flag.md#L82)
- [docs/systems/caves.md line 103](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/caves.md#L103)
- [docs/systems/companions.md line 254](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/companions.md#L254)
- [docs/systems/companions.md line 282](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/companions.md#L282)
- [docs/systems/consignment.md line 87](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/consignment.md#L87)
- [docs/systems/consignment.md line 115](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/consignment.md#L115)
- [docs/systems/crafting.md line 66](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/crafting.md#L66)
- [docs/systems/crafting.md line 76](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/crafting.md#L76)
- [docs/systems/cures.md line 79](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/cures.md#L79)
- [docs/systems/dungeon-calls.md line 41](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/dungeon-calls.md#L41)
- [docs/systems/dungeon-calls.md line 48](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/dungeon-calls.md#L48)
- [docs/systems/egypt-temple.md line 100](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/egypt-temple.md#L100)
- [docs/systems/egypt-temple.md line 110](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/egypt-temple.md#L110)
- [docs/systems/events.md line 38](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/events.md#L38)
- [docs/systems/fellow-pets.md line 57](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/fellow-pets.md#L57)
- [docs/systems/fellow-pets.md line 74](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/fellow-pets.md#L74)
- [docs/systems/flowers.md line 29](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/flowers.md#L29)
- [docs/systems/forgotten-world.md line 53](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/forgotten-world.md#L53)
- [docs/systems/fortress-war.md line 131](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/fortress-war.md#L131)
- [docs/systems/fortress-war.md line 402](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/fortress-war.md#L402)
- [docs/systems/free-pvp.md line 56](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/free-pvp.md#L56)
- [docs/systems/free-pvp.md line 64](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/free-pvp.md#L64)
- [docs/systems/global-chat.md line 36](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/global-chat.md#L36)
- [docs/systems/guild-crests.md line 47](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/guild-crests.md#L47)
- [docs/systems/guild-extras.md line 125](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/guild-extras.md#L125)
- [docs/systems/guild-roles.md line 35](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/guild-roles.md#L35)
- [docs/systems/guild-wars.md line 72](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/guild-wars.md#L72)
- [docs/systems/guild-wars.md line 81](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/guild-wars.md#L81)
- [docs/systems/item-boxes.md line 56](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/item-boxes.md#L56)
- [docs/systems/item-exchange.md line 52](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/item-exchange.md#L52)
- [docs/systems/item-extras.md line 58](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/item-extras.md#L58)
- [docs/systems/item-extras.md line 75](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/item-extras.md#L75)
- [docs/systems/item-links.md line 36](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/item-links.md#L36)
- [docs/systems/item-links.md line 42](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/item-links.md#L42)
- [docs/systems/jobs.md line 133](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/jobs.md#L133)
- [docs/systems/jobs.md line 238](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/jobs.md#L238)
- [docs/systems/jupiter-temple.md line 73](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/jupiter-temple.md#L73)
- [docs/systems/jupiter.md line 29](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/jupiter.md#L29)
- [docs/systems/party-guide.md line 31](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/party-guide.md#L31)
- [docs/systems/party-guide.md line 36](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/party-guide.md#L36)
- [docs/systems/party_extras.md line 46](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/party_extras.md#L46)
- [docs/systems/pharaoh-tomb.md line 67](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/pharaoh-tomb.md#L67)
- [docs/systems/pharaoh-tomb.md line 86](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/pharaoh-tomb.md#L86)
- [docs/systems/prize-draw.md line 33](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/prize-draw.md#L33)
- [docs/systems/prize-draw.md line 38](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/prize-draw.md#L38)
- [docs/systems/prize-draw.md line 42](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/prize-draw.md#L42)
- [docs/systems/quest-fights.md line 22](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/quest-fights.md#L22)
- [docs/systems/renaming.md line 69](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/renaming.md#L69)
- [docs/systems/request-identification.md line 47](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/request-identification.md#L47)
- [docs/systems/sky-temple.md line 48](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/sky-temple.md#L48)
- [docs/systems/stalls.md line 68](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/stalls.md#L68)
- [docs/systems/stalls.md line 126](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/stalls.md#L126)
- [docs/systems/stalls.md line 145](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/stalls.md#L145)
- [docs/systems/stealth.md line 83](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/stealth.md#L83)
- [docs/systems/survival-arena.md line 87](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/survival-arena.md#L87)
- [docs/systems/survival-arena.md line 101](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/survival-arena.md#L101)
- [docs/systems/target-support.md line 22](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/target-support.md#L22)
- [docs/systems/test-arena.md line 84](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/test-arena.md#L84)
- [docs/systems/test-arena.md line 117](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/test-arena.md#L117)
- [docs/systems/titles.md line 74](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/titles.md#L74)
- [docs/systems/titles.md line 90](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/titles.md#L90)
- [docs/systems/transformations.md line 116](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/transformations.md#L116)
- [docs/systems/treasure-boxes.md line 32](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/treasure-boxes.md#L32)
- [docs/systems/vicious-shadows.md line 58](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/vicious-shadows.md#L58)
- [docs/systems/weather.md line 18](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/weather.md#L18)
- [docs/systems/white-viper.md line 68](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/docs/systems/white-viper.md#L68)
- [silkroad-agent/src/game/mastery.rs line 40](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/mastery.rs#L40)
- [silkroad-agent/src/game/mastery.rs line 96](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/mastery.rs#L96)
- [silkroad-agent/src/game/mastery.rs line 101](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/mastery.rs#L101)
- [silkroad-agent/src/game/mastery.rs line 112](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/mastery.rs#L112)
- [silkroad-agent/src/game/mastery.rs line 143](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/game/mastery.rs#L143)
- [silkroad-agent/src/population/queue.rs line 142](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/population/queue.rs#L142)
- [silkroad-agent/src/sync/system.rs line 670](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/sync/system.rs#L670)
- [silkroad-agent/src/sync/system.rs line 754](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/silkroad-agent/src/sync/system.rs#L754)
- [tools/parity-audit.mjs line 31](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/tools/parity-audit.mjs#L31)
- [tools/parity-audit.mjs line 64](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/19f933ff4142e3dab7583a804b0d16a640e4fa42/tools/parity-audit.mjs#L64)
