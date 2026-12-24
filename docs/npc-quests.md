# NPC quest coverage in 1.696

The [quest index](quest-coverage.tsv) lists all 1,248 records by ID, title, level, NPCs and availability. The level 110 server reports **454 available quests** across the two origins. A character sees a subset based on origin, prerequisites, level and completion history.

The regional table uses the extracted Media data. Run `python tools/regional_quests.py PATH_TO_TEXTDATA --check` to validate the checked-in rules and print a route audit. Omit `--check` to regenerate after updating the extraction. The generator reads QuestData, QuestContentsData, Quest, CharacterData, ItemData, RefQuestReward, RefQuestRewardItems, NpcPos and the English quest text tables. The published client catalogue contains 1,248 active quest records.

| Rules | Records |
| --- | ---: |
| Defeat one or two monster types | 66 |
| Collect monster drops | 106 |
| Deliver one or two packages | 102 |
| Visit another NPC | 24 |
| Inventory expansions with monster drops | 6 |
| Goods Supplier equipment gifts | 64 |
| Egypt field quests | 116 |
| **Total rules** | **484** |

The original regional records span CH, WC, EU, CA and KT. Of these, 108 records require at least one predecessor. A character must return to the specified NPC and complete the earlier quest to unlock the next step. The existing normal, non-party monster credit rule is retained. Media lists collection sources without disclosing server drop odds. The local policy is 100% for eligible kills, except for the existing 50% Movoi/Elemental Roots quest (1245). Earth Ghosts (1179) uses the monster named in the objective since its field marker includes three other enemy types.

Of the 304 regional and inventory rules, 286 have complete routes through non-dungeon NpcPos records. Four hunts and seven collections have their targets only in the Donwhang cave, and seven subsequent deliveries depend on them. A target in a dungeon counts if the dungeon loads and an open gate leads there, see [caves and dungeons](systems/caves.md). The map marker of such a hunt points at the entrance of the cave. With `caves = false` these quests are not offered. The live count also depends on the host's active navigation regions and level cap. The agent checks loaded quest codes, objective count, item references and NPC/monster availability before offering a quest.

## Egypt field quests

Quests 424 through 539 include 24 conversations, 38 package deliveries, 8 hunts and 46 collection quests. Of those, 74 depend on an earlier quest. Each is a one-time quest according to its Media description. Both clients use the same NPC, objective and reward rules. The server verifies the quest code and the published EXP, skill points and gold before enabling an offer. A single database transaction updates the turn-in state, inventory and gold. The existing reward ledger settles EXP and skill points.

The generator uses counts from the tracked objective if dialogue disagrees. Quest 474 uses the second quest item, the sword mentioned in the objective. The first item is armor. The local guaranteed collection policy applies here too. The next main story stage needs the Sphinx heart encounter. The later training missions are explicitly repeatable and require separate rules for reacceptance and settlement.

Run `python tools/egypt_quests.py PATH_TO_TEXTDATA --check` to compare the generated rules to the extraction. The [skill and quest report](skill-parity.md) covers verification and remaining work.

## Inventory expansion

The journal stores each completed expansion. Login recovers the corresponding bag capacity before loading items, including those in newly unlocked slots. The same completion transaction removes the materials. On success the agent reports the increased inventory size through `0x3092` with kind 1. Sizes below include 17 reserved slots.

| Quest IDs | Level | NPC location | Turn-in | New size |
| --- | ---: | --- | --- | ---: |
| 220 / 252 | 5 | Jangan / Constantinople | 10 strong straws / Movoi's grass | 59 |
| 221 / 253 | 30 | Donwhang / Samarkand | 20 mage charms / other world's fur | 63 |
| 222 | 60 | Hotan | 30 strong spider webs and a fee | 67 |
| 223 | 90 | Roc Mountain | 50 light feathers | 71 |

Both origin routes feed into Hotan. The price in `SN_TALK_QSP_KT_EXINVENTORY_3_02` and `_05` is two General's Tokens through level 70 or 10,000 gold at level 71 and above. The paid turn-in waits for previous vital saves and holds the live pouch during the database commit. The award, consumed items and gold change share the transaction. An isolated test in `silkroad-agent/tests/jangan_quests.rs` exercises insufficient funds, stale stacks, success and duplicate completion.

## Goods Suppliers

The local level 110 route test found all 64 supplier quests available. The towns are Jangan and Donwhang for Chinese characters, Constantinople and Samarkand for European characters, and Hotan for both. Each origin has one-time weapon, shield, armor and accessory quests at levels 1, 8, 16, 24, 32, 42, 52 and 64. The minimum level comes from QuestData. The implementation leaves earlier unclaimed tiers available. The client tables do not establish an upper cutoff.

The server offers five Chinese or nine European weapons. It resolves a six-piece defense set for the character model, or a necklace, earrings and two separate rings for the accessory reward. Armor set expansion uses the matching region, gender, grade, equipment family and rarity from the local item table. Choosing the helm instead of the alternate head cover is a local decision. The server checks the entire bundle on a copy of the bag, then saves the one-time claim and the inventory changes in one transaction. No player-supplied item IDs are inserted directly.

## Reproducing the live coverage count

Run the ignored `packed_quest_routes` test from the server project with `--nocapture` and save its output to `target/npc-routes.log`. Run `python tools/goods_supplier.py PATH_TO_TEXTDATA --check` and `python tools/quest_coverage.py PATH_TO_TEXTDATA`. The packed test loads the server's region configuration. Skipping that configuration overstates the result by 12 quests on this installation.

| Index status | Count | Meaning |
| --- | ---: | --- |
| AVAILABLE | 484 | The configured world has the required route, subject to individual eligibility |
| NO_RULE | 764 | Catalogued without a server rule |

## Remaining catalogue

764 other records still need explicit server rules. Their code groups are SD (110), JUPITER (127), TRADE (103), FW (98), AR (82), DAILY (65), TQ (59), RM (37), SKYTEMPLE (26), CH/EU HWAN (28), ALL (13), KT (9), 2011 (6) and GUIDE (1). The remaining families include timed events, repeat limits, job and instance requirements, item choices, and scripted encounters. The catalogue alone does not implement those systems.
