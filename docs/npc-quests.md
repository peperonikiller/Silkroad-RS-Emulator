# NPC quest coverage in 1.696

The [quest index](quest-coverage.tsv) lists all 1,248 records by ID, title, level, NPCs and availability. The level 110 server reports **873 available quests** across the two origins. A character sees a subset based on origin, prerequisites, level and completion history.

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
| Hunts, collections, deliveries and errands with limits, jobs or deeds | 389 |
| **Total rules** | **873** |

The original regional records span CH, WC, EU, CA and KT. Of these, 108 records require at least one predecessor. A character must return to the specified NPC and complete the earlier quest to unlock the next step. The existing normal, non-party monster credit rule is retained. Media lists collection sources without disclosing server drop odds. The local policy is 100% for eligible kills, except for the existing 50% Movoi/Elemental Roots quest (1245). Earth Ghosts (1179) uses the monster named in the objective since its field marker includes three other enemy types.

Of the 304 regional and inventory rules, 286 have complete routes through non-dungeon NpcPos records. Four hunts and seven collections have their targets only in the Donwhang cave, and seven subsequent deliveries depend on them. A target in a dungeon counts if the dungeon loads and an open gate leads there, see [caves and dungeons](systems/caves.md). The map marker of such a hunt points at the entrance of the cave. With `caves = false` these quests are not offered. The live count also depends on the host's active navigation regions and level cap. The agent checks loaded quest codes, objective count, item references and NPC/monster availability before offering a quest.

## Egypt field quests

Quests 424 through 539 include 24 conversations, 38 package deliveries, 8 hunts and 46 collection quests. Of those, 74 depend on an earlier quest. Each is a one-time quest according to its Media description. Both clients use the same NPC, objective and reward rules. The server verifies the quest code and the published EXP, skill points and gold before enabling an offer. A single database transaction updates the turn-in state, inventory and gold. The existing reward ledger settles EXP and skill points.

The generator uses counts from the tracked objective if dialogue disagrees. Quest 474 uses the second quest item, the sword mentioned in the objective. The first item is armor. The local guaranteed collection policy applies here too. The main story goes on in the [Pharaoh's Tomb](systems/pharaoh-tomb.md) with quest 540, among the [further quests](#further-quests). The repeatable training missions are among the [further quests](#further-quests).

Run `python tools/egypt_quests.py PATH_TO_TEXTDATA --check` to compare the generated rules to the extraction. The same tool writes the 27 quests of the temple gods and the temple contest, see [Egypt temple](systems/egypt-temple.md). The [skill and quest report](skill-parity.md) covers verification and remaining work.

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

## Further quests

`tools/more_quests.py` generates 389 rules: the way to the berserk level (28, see [Test Arena](systems/test-arena.md)), Tomb of Qin-Shi (38), Roc Mountain (12), Taklamakan (4), Egypt (83), [Forgotten World](systems/forgotten-world.md) (93), beginner support (5), job quests (96) and daily quests (30). Its tables name the quests and the speeches. Targets, amounts, people, limits and rewards come from the client data. Run `python tools/more_quests.py PATH_TO_TEXTDATA --check`. None of these quests was tested with the official client yet.

**Repeats.** The limit is the one in the client text: once, a number of times, without limit, or once a day. `character_quests` counts the completions. A quest can be taken again only after the reward of the last time was stored. Giving up a repeated quest keeps the count.

**Daily quests.** Six quests, each in five towns. The five versions count as one: one of them a day, and any daily manager pays. The day changes at midnight UTC, like the attendance event. The text says that the reward grows, but not how, so the server pays the published start value (213 to 1489 skill points).

**Job quests.** They need the job and the outfit, and deliveries also need a transport beside the player.

- The first answer is Safe Mode with half of the job experience, the second is Danger Mode.
- Safe Mode takes a player out of the fights between hunters and thieves until the quest ends. It does not count while the transport carries trade goods.
- Collections can be repeated. Fewer items pay the published experience for each, the full number pays 10% more.
- Job experience is stored in the same transaction as the turn-in.
- The two Egypt messengers for unions (605, 606) need the job, but no outfit.

**People on the way.** Quests 133, 264, 273, 285, 291 and 416 send the player to somebody else first. Every handover checks its items and the space in the bag. Giving up takes all quest items back.

**Things outside of a quest.** 413 counts when the player opens the academy matching list, 414 when a friend request is sent, 417 when equipment is dismantled and 419 when the player leads an academy.

**Monsters by level.** Some collections name levels instead of monsters. They count every ordinary monster of these levels that appears in the fields, the Donwhang cave, the tomb down to level 4 and the temple.

**Local choices**

- Items always drop for an eligible kill. The client data has no chances.
- Champions, giants, uniques and party monsters count like the ordinary monster of the same name. Owner decision of 26 December.
- The outfit is needed for the start and the turn-in. A delivery needs the transport both times.
- Quest 46 collects only the first of its three items. The texts do not mention the others.
- The texts of 827 and 828 name another level and amount than their title and the reward table. The server follows the title and the table.
- Quests 296 and 297 name a code that does not exist. The text sends the player to WalYoung in the Wealthy Village, and the server uses that NPC.
- Where the client has no English speech, the dialogue shows the name of the quest.
- Job quests and quests with several givers have no marker on the map before they are taken.

## Reproducing the live coverage count

Run the ignored `packed_quest_routes` test from the server project with `--nocapture` and save its output to `target/npc-routes.log`. Run `python tools/goods_supplier.py PATH_TO_TEXTDATA --check` and `python tools/quest_coverage.py PATH_TO_TEXTDATA`. The packed test loads the server's region configuration. Skipping that configuration overstates the result by 12 quests on this installation.

| Index status | Count | Meaning |
| --- | ---: | --- |
| AVAILABLE | 897 | The configured world has the required route, subject to individual eligibility |
| ROUTE | 1 | Has a rule, but a target has no place. The last column has the reason |
| REQUIRES | 2 | Has a rule, but the chain before it cannot be started. The last column has the reason |
| NO_RULE | 348 | Catalogued without a server rule. The last column has the reason |

## Quests that are not offered

348 records have no rule. 252 of them are above level 110: JUPITER (127), AR (82), SKYTEMPLE (26), DAILY (15) and TRADE (2). The other 96 are listed below, with the 3 that have a rule and cannot be started. The [index](quest-coverage.tsv) has the reason for each quest, taken from `tools/unoffered_quests.py`.

| Quests up to level 110 | Offered | Not offered | Main reasons |
| --- | ---: | ---: | --- |
| Forgotten World | 93 | 5 | The talisman book, and a monster without a place |
| Egypt | 223 | 3 | Haroeris has no place, see [Egypt temple](systems/egypt-temple.md) |
| Hwan | 28 | 0 | |
| Roc Mountain | 12 | 25 | Roc is closed, capture and party objectives, unknown amounts |
| Tomb of Qin-Shi | 38 | 21 | Capture and summon objectives, digging, tomb below level 4 |
| Genie's Lamp | 0 | 20 | Random reward without published chances |
| Tutorial | 0 | 6 | No reward, or free potions of unknown number |
| Taklamakan | 4 | 5 | Time limit of 4 days without a unit, and its followers |
| Job quests | 96 | 5 | Merchant job, places above level 110 |
| Beginner support | 5 | 5 | Unpublished event rules, unknown place |
| Potion merchants | 0 | 3 | Premium items, marked as not available |
| Guide entry | 0 | 1 | Not a quest |

## Test with the official client

1. Take 254 from the armor trader in Jangan at level 81. Finish it, reconnect, and take it again. After three times it must not be offered.
2. Take 273 from Gwakwi in Jangan at level 90, visit Haraho in Donwhang and return. Give it up once on the way. All its items must be gone.
3. Try the same with a full bag. The NPC must refuse, and nothing may change.
4. Take a daily quest in Jangan. The managers of the other towns must offer nothing until the next day. Turn it in at another town.
5. Wear a hunter outfit and take 815. Check both modes, a turn-in with a few items and one with all of them, and the job experience.
6. Take 833 with a transport, then try to turn it in without one.
7. In Safe Mode, let a thief attack outside a town. It must fail. With goods on the transport it must work.
8. Read every page of a dialogue. A page with a wrong or empty text is a fault of `SPEECHES` in `tools/more_quests.py`.
9. Kill a quest monster with poison, and Apis for quest 539. Both must count.
