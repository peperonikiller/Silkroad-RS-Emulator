# NPC quest coverage in 1.696

The [quest index](quest-coverage.tsv) lists all 1,248 records by ID, title, level, NPCs and availability. The level 140 server offers **1,245 quests** across the two origins. A character sees a subset based on origin, prerequisites, level and completion history.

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
| Hunts, collections, deliveries and errands with limits, jobs or deeds | 695 |
| Egypt temple | 27 |
| Genie's Lamp, see [genie](systems/genie.md) | 35 |
| Weekend gifts of Event So-Ok | 4 |
| **Total rules** | **1,243** |

Owned quest items show the owner's public name on the ground. The agent saves the name when the item falls, including a job alias if active. The character ID controls pickup even after reconnect. Trade goods retain their trader's name.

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

The local route test found all 64 supplier quests available. The towns are Jangan and Donwhang for Chinese characters, Constantinople and Samarkand for European characters, and Hotan for both. Each origin has one-time weapon, shield, armor and accessory quests at levels 1, 8, 16, 24, 32, 42, 52 and 64. The minimum level comes from QuestData. The implementation leaves earlier unclaimed tiers available. The client tables do not establish an upper cutoff.

The server offers five Chinese or nine European weapons. It resolves a six-piece defense set for the character model, or a necklace, earrings and two separate rings for the accessory reward. Armor set expansion uses the matching region, gender, grade, equipment family and rarity from the local item table. Choosing the helm instead of the alternate head cover is a local decision. The server checks the entire bundle on a copy of the bag, then saves the one-time claim and the inventory changes in one transaction. No player-supplied item IDs are inserted directly.

## Further quests

`tools/more_quests.py` generates 695 rules: the way to the berserk level (28, see [Test Arena](systems/test-arena.md)), Tomb of Qin-Shi (59), Roc Mountain (38, six of them for the [key of the peak](#the-key-of-mount-roc)), Taklamakan (9), Egypt (83), [Forgotten World](systems/forgotten-world.md) (98), beginner support (6), job quests (98), trade markets (3), potion merchants (3), first steps (4), daily quests (30), Jupiter (129), Arabia (82) and the Sky Temple (26). Its tables name the quests and the speeches. Targets, amounts, people, limits and rewards come from the client data. Run `python tools/more_quests.py PATH_TO_TEXTDATA --check`. A few of them were tried with the official client, see the pages of the areas.

**Repeats.** The limit is the one in the client text: once, a number of times, without limit, or once a day. `character_quests` counts the completions. A quest can be taken again only after the reward of the last time was stored. Giving up a repeated quest keeps the count.

**Daily quests.** Six quests, each in five towns. The five versions count as one: one of them a day, and any daily manager pays. The day changes at midnight UTC, like the attendance event. The text says that the reward grows, but not how, so the server pays the published start value (213 to 1489 skill points).

**Job quests.** They need the job and the outfit, and deliveries also need a transport beside the player.

- The first answer is Safe Mode with half of the job experience, the second is Danger Mode.
- Safe Mode takes a player out of the fights between hunters and thieves until the quest ends. It does not count while the transport carries trade goods.
- Collections can be repeated. Fewer items pay the published experience for each, the full number pays 10% more.
- Job experience is stored in the same transaction as the turn-in.
- The two Egypt messengers for unions (605, 606) need the job, but no outfit.

**People on the way.** Quests 133, 264, 273, 285, 291 and 416 send the player to somebody else first. Every handover checks its items and the space in the bag. Giving up takes all quest items back.

**Round.** 91, 92 and 96 follow each other. The first one opens again only after the last, as their texts say.

**Things outside of a quest.** 413 counts when the player opens the academy matching list, 414 when a friend request is sent, 417 when equipment is dismantled and 419 when the player leads an academy.

**Living monsters.** 131 (Slow One), 265 (thief) and 298 (Tomb Snake Master) ask for a living monster. The player selects it and uses the item of the quest. A caught monster is gone for everybody else and walks behind its captor under the captor's name. It is lost when its time is over (50 minutes for 131, 60 for 298), when the captor dies, and when the captor signs out. The hunt then starts again. The giver has more powder or rope once a day, and more feed for 131 at any time.

**Quests with a clock.** 39 ends after two hours, also while the player is away. In 137 the player brings feathers or waits. `character_quests.due_at` keeps the end.

**How a captive appears.** The captives are characters of type 1.2.3.6 and follow the player as a companion does. In spawn packets (3015, 3019) such an entry ends, after the usual character part, with the name of the owner and the world ID of the owner (u32). Other companions have more fields there. The client reads the name in `009D27D0`, where subtype 6 reads nothing else, and the ID in `009D1E90`. Only the single 3015 has the spawn event byte behind it. This comes from the program code and was not yet seen on screen in the official client. The Rust client does not know this form yet.

**Items that work in one place.** 140 (essences on the seven peaks, in the order of the speech), 286 (pickaxes on the third and fourth level of the tomb) and 418 (a flag in front of the Donwhang cave).

**Fights of a party.** 141, 276, 287, 294 and 311, see [Fights of a party for a quest](systems/quest-fights.md).

**Played scenes.** 304, 307, 308 and 310 play with ShinMoo and WalYoung in a copy of the tomb, see [the end of the White Viper story](systems/white-viper.md). That page also says what of 304 to 312 was read and what was chosen.

**Monsters by level.** Some collections name levels instead of monsters. They count every ordinary monster of these levels that appears in the fields, the Donwhang cave, the tomb down to level 4 and the temple.

**Local choices**

- Items always drop for an eligible kill. The client data has no chances.
- Champions, giants, uniques and party monsters count like the ordinary monster of the same name. Owner decision of 26 December.
- The outfit is needed for the start and the turn-in. A delivery needs the transport both times.
- Quest 46 collects only the first of its three items. The texts do not mention the others.
- The texts of 827 and 828 name another level and amount than their title and the reward table. The server follows the title and the table.
- Quests 296 and 297 name a code that does not exist. The text sends the player to WalYoung in the Wealthy Village, and the server uses that NPC.
- Where the client has no English speech, the dialogue shows the name of the quest.
- Capturing: 50% for each use, 10 seconds between two uses, 5 items at a time. The client has words for a failure, for the pause and for a second set, but no numbers. 60 minutes for 265, which has no time in its texts.
- A captive that cannot follow any more, for example after a gate, appears again next to its captor.
- Quest 39 says "within 4 days" in the speech and "within 120 minutes" in the notes. So a day has 30 minutes, and the two months of 137 have 30 hours. The quest table says seven times for 39 and the text three times. The server follows the table.
- 128 needs one Champion of the Wing Tribe Guardians for each crystal.
- 140: the essences come from the giant monsters that the texts name, up to 20 at a time. A use finds grass in 50% of the cases, within 400 units of the Guardrokies.
- 286: 20 pickaxes once a day, each works once, 50% find a stone. The whole third and fourth level counts, because the texts call Bi Young "easily found" there.
- 300: every entertainer can be asked, in any order.
- 418: within 300 units of the gate of the cave.
- Job quests and quests with several givers have no marker on the map before they are taken.
- The 1.696 quest tracker globe has its own input. In 0x3013 and 0x30D5 a ready quest has status 8 and flags 0x58. After the objectives, bit 0x40 adds a byte count and that many little-endian u32 NPC reference IDs. Hunting stays at 0x18. For quest 1251 the single entry is 7508 (Adventurer). The client resolves it through its NPC positions. ShinMoo is inside a scene, so the list uses Leebaek like the outdoor marker.
- The quest-list globe checks each objective's byte immediately after its index. Send 1 while hunting and 0 for every objective once the journal is ready. Keep the objective text and counts in both the live update (0x30D5) and the login snapshot (0x3013). A remaining active objective can keep the map on the hunt even with status 8 and a valid receiver list.
- In the local client, 010180DC reads this byte into the objective at +4. The map check at 010904F0 counts inactive objectives. The map skips the hunting area at 01090242 and uses the receiver path at 01090384 when all objectives are inactive. To reproduce, compare the globe for quest 1248 with seven and eight Baroi's Bolts, then reconnect before turning in.
- In the local 1.696 build, 010186BB reads this list into the quest at +0x20. The ready check at 00F84DCF raises UIIT_MSG_MAP_ERR when it is empty. The map path at 01092181 iterates the list and calls 00904130 at 01092244 for a position. Separate outdoor marker coordinates alone cannot satisfy the empty-list check.
- Quest 1752 is a known data gap. Scout Mallarun (40523) has a [local placement](systems/arabia.md) in region 21594 beside Scout Nadamun. The outdoor marker can use that position. The globe may fail to resolve Mallarun because the 1.696 NPC position table lacks that entry.
- Outdoors, a quest ready to turn in uses a kind 3 marker for the receiving NPC. The server replaces the objective marker with 0x30D7 and 0x30D6 when needed. On login the same location goes into the 0x3013 snapshot or its overflow updates. The region and coordinates are sent even without a linked NPC UID.
- If several NPCs accept the same turn-in, the server selects the closest receiver region by squared distance on the outdoor region grid, breaking ties in receiver table order. This is a local choice. It does not measure walking distance or restrict which listed NPC can accept the quest. Cave entrances and the existing exclusion of outdoor markers while inside a dungeon are unchanged.
- To check the globe button on 1.696, finish an outdoor hunt or collection, open the quest log and click the globe before handing in. Check the receiver location, repeat after reconnect and confirm the turn-in marker disappears after payment. A repeated quest may show a fresh offer.

## Weekend gifts of Event So-Ok

"The Golden Weekend for Beginners" is four quests of Event So-Ok (3861). Each is open for one hour on Friday, Saturday and Sunday and gives three scrolls.

| Quest | Hour | Scroll | Key in the configuration |
| --- | --- | --- | --- |
| 420 | 11:00 to 12:00 | Instant Return Scroll (24640) | `return-scrolls` |
| 421 | 15:00 to 16:00 | Beginner's Shift Scroll (24198) | `speed-scrolls` |
| 422 | 19:00 to 20:00 | Skill experience, 10% (24641) | `skill-scrolls` |
| 423 | 23:00 to 24:00 | Beginner Scroll of Experience, 100% (24196) | `experience-scrolls` |

**From the client data.** The days, the hours, So-Ok as giver and receiver, the scrolls and their number. The quest text says "Can be performed once every Friday, Saturday and Sunday", so each gift comes once on each of the three days. The level in the quest table is 1 and there is no upper limit, although the title says "for Beginners".

**Once per account.** The owner decided that a gift counts for the account, whichever character takes it. It counts when the scrolls are handed over, in the same transaction, in `account_event_claims` under `quest-420` to `quest-423`. A quest that is given up, runs out or does not fit in the bag costs nothing. The other characters of the account are not offered a gift that the account has had that day. If two of them took the quest before that, the first to hand it over gets the scrolls, and the quest of the other ends with its hour.

**Only in the hour.** The owner decided that nothing can be redeemed for an event that is over. So-Ok neither offers nor hands over a gift after its hour, also not after a new login.

**Clock.** The hours use the clock of the machine that runs the agent, like the balloon event, the arenas and the fortress war (`game/events/schedule.rs`). `[game.events.weekend-gifts]` changes days and hours, and an empty list ends a gift. `weekend-gifts = false` under `[game.systems]` turns all of them off.

**Local choices**

- "11 o'clock" is the whole hour from 11:00 to 12:00.
- The player accepts the quest and talks to So-Ok once more for the scrolls. A full bag refuses them, and they can be fetched later in the same hour.
- A quest that is still open when its hour ends is removed. It does not count as taken.
- The day is that on which the hour began. If the clock is set back, also at the end of daylight saving time, nobody gets a second gift for the same day.
- The speeches of these quests exist in Korean only. The dialogue shows the name of the quest instead, and for a full bag a sentence of So-Ok from another event.

While So-Ok holds a [seasonal event](systems/seasonal-events.md) or the [prize draw](systems/prize-draw.md), she talks about that only. The gifts of these hours are not offered then.

## The key of Mount Roc

The gate to the peak asks for the Key of Bloodline (24164), see [caves and dungeons](systems/caves.md). There are two ways to get one:

- **Buy it.** Revolutionist Wing (41292) stands 56 metres from the gate, on the outside, and sells the key for 5,000,000 gold. Shop and price come from the client data.
- **Earn it.** Village Chief Bukra (5903) gives three quests from level 90. Every key takes a whole round.

| Quest | Task | Reward |
| --- | --- | --- |
| 91 Test of village chief | Scout voucher from a Paeders scout (24179), Commander voucher from a Black-eagle commander (24180), Slave's Lithography from Slave Jabur (5904) | None |
| 92 Preparation of material 1 | 5 red stones from the Wing Tribe and its Guardians, 7 blue ones from its Chasers and Attackers | None |
| 96 Preparation of material 2 | Defeat the seven Guardrokies (5872 to 5878), one on each peak | The key and one Mark of Alliance of each kind |

Quest 96 can only be taken in a party that shares experience and items. Nobody asks for the party later. Members in range share the kills if they have the quest themselves. The gate only looks for the key and leaves it in the bag.

The marks pay for three more quests, which can be repeated without limit:

| Quest | Person | Price | Reward |
| --- | --- | --- | --- |
| 374 | Salrihan (5907) | 7 marks of Recovery (24167) | 5 Recovery Essences (24168) |
| 375 | Anashya (5908) | 10 marks of Will (24292) | 3 Combat Essences (24169) |
| 376 | Bukra (5903) | 15 marks of Resurrection (24293) | 1 Light Revival Essence (24170) |

**From the client data**

- The amounts, people, rewards and the round. The advert of 91 asks for one voucher of each kind. Its monsters go by their names, and quest.txt has the monsters of 92 and 96.
- The places of the nine quest monsters (`NpcPos`). The Guardrokies come back after 50 to 70 seconds, the others after 8 to 12 (`mob-nests-1696.tsv`). They did not appear before, because the server left out all monsters of the quest type. Now it places those that an offered quest hunts.
- `QuestContentsData` lists two objectives of 91 and one of 96. The client has the texts of all three and seven, and the server sends these.

**Local choices**

- One Guardroky stands at each place, not the usual number of `spawner.amount`. Change `crowd` in `more_quests.rs`.
- Vouchers and stones always drop, like the items of all quests. Change the 100 in `tools/more_quests.py`.
- `QuestContentsData` names Jabur as the receiver of 91. The speeches give the turn-in to Bukra, and so does the server.
- The advert of 96 leaves out the mark of Recovery. The reward table and the text of the item have it, so it is paid.
- 96 has no speech for a player without a party. The one that asks for allies (02) is used for that and for the acceptance.
- Jabur has one speech for the handover (05). His reminder (06) follows it.
- The texts of 96 speak of a stone that takes up the souls. The server counts the victories and hands out no stone.
- `RefQuestReward` pays no experience for these quests. The numbers of the later, disabled quest QNO_N_RM_019 are not used.
- A second Combat Essence is refused while the first one runs (hit and parry rate, 30 each, for one hour).
- Marks count as soon as they are in the bag. They stay with a player who gives up.

## Quests with places and numbers of our own

The client data leaves something open for these quests. The rows below are local choices. The places are in `silkroad-agent/data/local-quest-places.tsv`, and `[game.systems] quest-places = false` removes the monsters again.

| Quests | Local choice |
| --- | --- |
| 377 to 384, Trading the spoils | Roc, Devil Shaitan and the four spirits stand on the open peak of Mount Roc, each alone. They come back after 90 to 180 minutes, like Tahomet. The Roc has 114,709,499 health, as much as Devil Shaitan. The client data says 1,451,891,045, so the bar of the client starts low |
| 162, Slave Escape Plan 4 | The Slave Watchers are `MOB_QT_01_WINGTRIBE`, whose Korean name is the same words. Eight nests stand beside those of the Wing Tribe Chasers |
| 806, Ghost Curse | One Ghost Curse waits in each Shipwreck of level 101 to 110, in the nest of a Ghost Beast. Nobody has to fight it to get through |
| 717, 757, 784, 799, Collections | The [collection book](systems/forgotten-world.md#talismans-and-the-collection-book) and the chances of the talismans |
| 211 to 213, Trade markets | The client says "Only For Merchants". This version has no such job, and the hunters do the trade, so the quests are for hunters. No outfit is needed. The texts promise trade afterwards, but no shop opens |
| 29, Resuscitation Potion | "Not available" is a wrong translation. The Korean line means "no condition". 20 of 100 monsters leave a Cursed Heart. Both races can take it, because its texts have speeches for both. Nobody gets another potion while holding 30, as the client says |
| 224, 398, Purification Seed and Fruit | 224 needs a running premium ticket and 398 one of PLUS. 50 of 100 monsters leave an item, and only while Gold Time is left for the day. The three times count for the character, not for each ticket. The merchant takes everything and pays the highest step that was reached, without a choice |
| 1117, 1123, First steps | The Medicine Supplier hands out 20 Standard Issue HP Recovery Potions, once for each time the quest is taken. They stay with a player who gives up |

The skill points for seeds and fruits are the numbers of the client. The next quest of this kind can be taken only after the last points were saved.

1116 and 1122 are talks without a reward, as the client says. 1121 and 1127 are notices without a receiver and are not offered.

**826 and 876** ask for goods of monsters from level 111 to 120. They are offered on a server with a highest level of 111 or more, with the monsters of the [field of Jupiter](systems/jupiter.md). The monsters of Arabia begin at level 121, those of the Sky Temple at 131, and the [temple of Jupiter](systems/jupiter-temple.md) has copies, so their monsters do not count.

**915 to 1041, Jupiter.** 42 quests of the field and 85 of the temple, under the same condition. See [Jupiter](systems/jupiter.md) and its [temple](systems/jupiter-temple.md).

**1448 to 1516 and 1752 to 1764, Arabia.** 82 quests, on a server with a highest level of 121 or more. The reward table has no rows for them, so the rewards come from the task texts. See [Arabia](systems/arabia.md) and its [dungeons](systems/arabia-dungeon.md).

**1780 to 1805, Sky Temple.** 26 quests, on a server with a highest level of 125 or more, most of them from 131. Monsters and rewards come from the task texts. See [Sky Temple](systems/sky-temple.md).

## Reproducing the live coverage count

Run the ignored `packed_quest_routes` test from the server project with `--nocapture` and save its output to `target/npc-routes.log`. Run `python tools/goods_supplier.py PATH_TO_TEXTDATA --check` and `python tools/quest_coverage.py PATH_TO_TEXTDATA`. The packed test loads the server's region configuration. Use the default level cap of 140 when regenerating the index.

| Index status | Count | Meaning |
| --- | ---: | --- |
| AVAILABLE | 1,245 | The configured world has the required route, subject to individual eligibility. A lamp quest counts at the levels it is for |
| ROUTE | 0 | The quest has a rule but a required route or level is unavailable |
| REQUIRES | 0 | Has a rule, but the chain before it cannot be started. The last column has the reason |
| NO_RULE | 3 | Catalogued without a server rule. The last column has the reason |

## Quests that are not offered

The guide entry and two tutorial notices have no quest rule. The [index](quest-coverage.tsv) includes 254 more routes than the former level 110 configuration, including the two job quests requiring monsters at level 111 or higher. Availability still depends on individual eligibility.

| Selected quest groups at cap 140 | Offered | Not offered | Main reasons |
| --- | ---: | ---: | --- |
| Forgotten World | 98 | 0 | |
| Egypt | 226 | 0 | |
| Hwan | 28 | 0 | |
| Roc Mountain | 37 | 0 | |
| Tomb of Qin-Shi | 59 | 0 | |
| Genie's Lamp | 35 | 0 | |
| Tutorial | 4 | 2 | Notices without a receiver and a reward |
| Taklamakan | 9 | 0 | |
| Job quests through level 110 | 101 | 0 | Includes both quests requiring level 111+ monsters |
| Beginner support | 10 | 0 | |
| Potion merchants | 3 | 0 | |
| Guide entry | 0 | 1 | Not a quest |

## The reward window

Switch: `reward-window` under `[game.systems]`, on by default (owner decision of 29 December). The end of a quest opens the window of the client (`3514`) with EXP, SP, SP EXP and gold, instead of the question in the dialogue.

- The client takes the amounts from its own `RefQuestReward`. So the window opens only where that row has exactly what the server pays. 369 quests of the 1.696 data fit.
- All others keep the question: quests with items or a choice of items, jobs, amounts that grow with the level (`RefQuestRewardGrade`), pay by count, and rows with a condition or another amount.
- The button "Reward" closes the NPC first (`704B`) and then asks (`7515`). The server keeps the open turn-in for 350 ms after the close, like it does for shops, and takes one answer for exactly this quest. The player must still stand at the NPC. After the payment there is only the notice, because the NPC is closed.
- Closing the window sends only `704B`. Nothing is paid, and the NPC offers the turn-in again.
- **Unknown:** whether the original server used this window for all quests, some of them or none.

## Test with the official client

1. Take 254 from the armor trader in Jangan at level 81. Finish it, reconnect, and take it again. After three times it must not be offered.
2. Take 273 from Gwakwi in Jangan at level 90, visit Haraho in Donwhang and return. Give it up once on the way. All its items must be gone.
3. Try the same with a full bag. The NPC must refuse, and nothing may change.
4. Take a daily quest in Jangan. The managers of the other towns must offer nothing until the next day. Turn it in at another town.
5. Wear a hunter outfit and take 815. Check both modes, a turn-in with a few items and one with all of them, and the job experience.
6. Take 833 with a transport, then try to turn it in without one.
7. In Safe Mode, let a thief attack outside a town. It must fail. With goods on the transport it must work.
8. Read every page of a dialogue. A page with a wrong or empty text is a fault of `SPEECHES` in `tools/more_quests.py`.
9. Take 91 from Bukra at level 90 and play the round to the key, with two players for 96. Look at the list of objectives: 91 must show three, 96 seven. Check that every Guardroky can be reached on foot, and that only one stands on each peak. Go through the gate with the key. It must still be in the bag. Bukra must offer 91 again, not 96.
10. Buy the key from Wing next to the gate.
11. Bring 7 marks to Salrihan. Take the quest once with the marks in the bag and once without. Use each of the three essences.
12. Kill a quest monster with poison, and Apis for quest 539. Both must count.
13. Take 298 from Leebaek at level 98. Select a Tomb Snake Master and use the powder. The caught snake must walk behind the character with the name of the character, also for a second player and for somebody who arrives later. Use a gate. Sign out: the snake is gone and the quest starts again.
14. Take 39 from Mamoje and wait two hours, or bring the teeth in time.
15. Take 137 from Bukra once with feathers. Read all pages of 138 to 140.
16. Talk to Event So-Ok on a Friday, Saturday or Sunday at 11, 15, 19 or 23 o'clock. Accept the gift, talk to her again and take the three scrolls. She must not offer it again until the next day, also after signing in again and also not to another character of the same account. Accept one just before the hour ends and wait: the quest must leave the list. Outside of the hour there must be no offer and no marker. To try it on another day, change `[game.events.weekend-gifts]`.
17. Go through the gate to the peak of Mount Roc. Look for the Roc, Devil Shaitan and the four spirits. Check that each is drawn, stands on the ground and can be hit, and that the bar of the Roc starts at about 8 %.
18. Take 162 from Shiphr after 134 and hunt ten Slave Watchers beside the Wing Tribe Chasers.
19. As a hunter take 211 from Seopok at level 20. Come back too early after each half: the speech names the missing one.
20. Take 29 from a potion merchant at level 20 and bring ten Cursed Hearts.
21. Start a premium ticket and take 224. Turn in 100 seeds: 300 skill points. Without a ticket nobody offers it.
22. With a new character take 1116 or 1122, then 1117 or 1123. Read the pages of the Medicine Supplier.
23. Play 304 to 312 with the steps in [the end of the White Viper story](systems/white-viper.md).
