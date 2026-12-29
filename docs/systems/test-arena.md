# Berserk level and the Test Arena

Switch: `test-arena` under `[game.systems]`, on by default. Quests 346 to 373 raise the berserk level of a character from 0 to 2, and quests 659 to 666 to 4. Four of them are fought in the Test Arena and four in a summoning ritual. Each player gets an own copy of the map. The machinery for copies is the one of [dungeon calls](dungeon-calls.md) and works without its switch.

Nothing here has been tried with the official client yet. The [test](#test-with-the-official-client) is at the end.

## The level

Migration `20261231020000_berserk_level.sql` adds `characters.berserk_level`, 0 for everybody. The quest reward writes it in the same transaction as the end of the quest. It never falls: a lower reward changes nothing.

| Quests | Level | Source |
| --- | --- | --- |
| 353, 367 | 1 | `refquestreward.txt`, column 16 counted from 0 |
| 359, 373 | 2 | the same |
| 660, 664 | 3 | the same |
| 662, 666 | 4 | the same |

No quest gives 5 or 6, but `hwanleveldata.txt` has names for six ranks.

| ID | Direction | Layout | Evidence | Address |
| --- | --- | --- | --- | --- |
| `30DF` | server | u32 object, u8 level | read. The client also changes the name of the rank | `00DDC880`, `00DDC8E0` |
| `3013` | server | u8 after the penalty for killed players | read | `009F7F90`, `00A113C0` |
| Spawn of a player | server | u8 after the scale | read | `00A11445` |

`30DF` goes to the player and to everybody who sees the player. The server keeps the level in the component `crate::game::hwan::BerserkLevel`.

**The look.** `009DC2F0` chooses it. Above level 0 the client takes the second berserk look by itself. The second byte of the berserk state (`BodyState::Berserk { enhanced }`) is something else: 1 gives the third look, "United Martial Berserk" of several players. So the server keeps sending 0 there. Only `30BF` has this byte (`00DDA3E0`). In a spawn (`3013`, `3015`, `3019`) every body state is one byte, and the client sets 0 itself (`009DF1F0`, `009DE8D0`).

**The macro** for the berserk mode does nothing at level 0 (`006DBBD0`).

## What the game data says

| World | Quest | Region | Foes |
| --- | --- | --- | --- |
| 36 `CH_HWAN_1_1` | 346 | 22966 | captain 23473, archers 23474 |
| 37 `CH_HWAN_2_1` | 354 | 22966 | captain 23479, surgeons 23480 |
| 38 `EU_HWAN_1_1` | 360 | 22454 | captain 23477, soldiers 23478 |
| 39 `EU_HWAN_2_1` | 368 | 22454 | captain 23482, surgeons 23483 |
| 32, 34 `CH_HWAN_1_5`, `2_5` | 352, 358 | 22966, inferred | ghosts 23476, 23481 |
| 33, 35 `EU_HWAN_1_5`, `2_5` | 366, 372 | 22454, inferred | ghosts 23476, 23481 |

- `gameworlddata.txt` allows 100 copies of each world for one player. No gate and no row of `gameworldconfigdata.txt` belongs to them. The way in is the talk with the giver of the quest.
- `refregion.txt` names the regions `hwanqeust_ch` and `hwanqeust_eu`. Both maps are in the client. Each has one object with a meaning, `level_up_quest.bsr` in the middle.
- Around that object is a round platform, 10 to 12 units high and about 150 units in radius. Its edge is closed in the navigation mesh, so the fight stays on it.
- The monsters have no places in `npcpos.txt`. They stand in no other region.
- `refquestreward.txt` has a row for each quest from 346 to 373. All are empty except for the levels above. The older reason "no published reward" was wrong.

## Rules from the texts of the client

- Level 95 for the first half of a chain and 100 for the second. Each quest can be done once.
- In a test the player defeats the captain or survives for 10 minutes. Soldiers appear on occasion.
- The client has a text for the last 5 minutes. Death ends the test.
- Whoever fails is brought back after 15 seconds and can try again.
- Only a player in the berserk mode can hurt the ghost of a ritual.
- The tests and the first ritual refuse a job outfit. The second ritual refuses a trade transport.
- The giver hands out the tools of a test or ritual at the way in. Giving the quest up takes everything back.
- The bell calls the Old Tombstone Ghost (23475) at one place. Traps catch a Bone General (3809). The energy is used on a living monster. The crystals search for a relic at one place.

## The scene of a ritual

Switch: `scenes` under `[game.systems]`, on by default. When the giver of a ritual says "begin", the client plays a scene at that place, and the way into the copy opens after it.

| ID | Direction | Layout | Meaning | Address |
| --- | --- | --- | --- | --- |
| `3CA2` | server | text name, u32 unused | Plays `script/q_script/<name>.txt` of Media.pk2. An unknown name does nothing. A scene that still runs ends first | `00DD9D50`, `00DDD2F0`, `009A3890` |
| `3567` | client | empty | Escape during a scene | `009A4CE0` |
| `3567` | server | empty | Ends the scene | `00DFC860`, `009997A0` |

- 352, 358, 366 and 372 have the scenes `qno_ch_hwan_1_5`, `qno_ch_hwan_2_5`, `qno_eu_hwan_1_5` and `qno_eu_hwan_2_5`. Each ends itself after 12 seconds. They play in the regions 25253 and 27728, where the two givers stand. So their place before the fight is **inferred** from the region and the words of the giver.
- All checks of the way in run before the scene and again after it. Escape opens the way at once. A dead player gets the refusal and does not enter. Whoever is on a loading screen or logs out does not enter either, and nothing is lost: the giver offers the way in again.
- Only the player sees the scene. The others see the character stand there.
- Local choice: the server waits one second longer than the scene.

The [White Viper story](white-viper.md#the-scenes-of-the-client) uses four more. Three have no use here:

| Scene | Place | Length |
| --- | --- | --- |
| `qno_tq_baekryoung_14` | Quest 308, in another part of the tomb, see the same page | 81 s |
| `roc_entrance`, `roc_entrance2` | Region 26045. Players in random looks gather in front of a gate | about 41 and 19 s |

The two scenes of Roc hide all players (`INVISIBLE_USER`). Their names do not occur in the program or in the text tables that were searched, so probably the server of the operator started them. When it did is unknown.

## Local choices

- **Soldiers.** Two every 60 seconds, and no more than six foes at once with their captain. The data has no numbers. Others are possible:

  ```toml
  [game.dungeons.test-arena]
  soldiers = 2
  seconds = 60
  most = 6
  ```

- The player arrives 120 units south of the middle. Soldiers come from a ring of 120 units.
- The way home also takes 15 seconds after a success. A dead player comes home alive with full health.
- Ten traps for each visit to the giver.
- About 20 crystals, as the text says, and a chance of 10 % for each search.
- A trap brings the Normal Spirit in 30 %, a Flutter Spirit in 40 % and nothing in 30 % of all cases. The caught monster leaves without a reward.
- A Trap of Eradication kills a surgeon and takes 5 % of the captain's health.
- The bell stays until the end of the quest. It can ring once a minute, also after a new login. It wakes no second ghost while the first one lives or its fragment lies on the ground. The ghost leaves after 10 minutes. Because the bell never runs out, the ghost gives what the quest needs and no experience, loot or berserk points.
- While nobody in the berserk mode can hurt the ghost of a ritual, it also loses all states and curses. A burn or poison from the berserk mode does not go on working after it.
- A monster whose spirit is caught counts as dead at once. A hit that is still on its way pays nothing, and a second trap gets nothing.
- Whoever has survived a test waits in the arena until the database has the success. Nobody is told "failed" after that, or while the last blow is still being stored.
- Monsters always drop what a quest needs, for the player who killed them. This is the local rule for all quests.
- The first tests and rituals have a text for the job outfit, and the second rituals have one for the transport. For every other reason the server sends the refusal of an instance dungeon (`B05A`, see [caves](caves.md#why-a-building-refuses)): `1C0B` busy, `1C30` riding, `1C36` dead. The receiver `00DC86D0` shows the text of the code and closes the window of a gate if one is open. It does not ask whether the player used a gate (**read**).
- The traps 23334, 23339 and 23454 have the type of an ordinary trap (3, 3, 13, 1) and not that of a quest item. The server treats them as quest items. The flags in `itemdata.txt` already keep them out of trades, stalls, both storages, shops and off the ground. The bag of a pet has no such flag, so the server refuses it.
- The reuse times are those of `itemdata.txt`: 60 seconds for 23334, 10 seconds for 23339, 23454 and the crystals. The crystals show a bar first, see [gathering](gathering.md).

## Inferred

- The rituals use the same region as the test of their people. The data has no other one.
- A ritual also lasts 10 minutes. The texts only have the last five.
- The places for the bell and the crystals are read from the descriptions and are approximate: a circle of 300 units for the bell and of 950 for the crystals.
- Quests 370 to 372 name the shaman of Jangan in the table. Their texts mean the witch of Constantinople (7505), so the server uses her.

## Not built or unknown

- A price for the Flutter Spirits. The giver takes them, but the amount is not in the client data, so nothing is paid.
- What gives the levels 5 and 6.
- Whether the client lets a player use the quest items of type 3, 3, 9, 0. The server handles the request, but only a live test can show it.
- What else the level changes in a fight. The server stores and shows it, and the [energy of life](energy-of-life.md) asks for it.

## The switch

Without `test-arena` none of the quests 346 to 373 can be taken, and so 659 to 666 stay locked. Levels that a character already has remain. A quest that was already taken stays in the book. It can be given up, which takes its items back. The way into the arena answers "Unable to create instance dungeon now" and hands out nothing. A quest that needs no arena can still be finished.

## Test with the official client

1. Chinese character, level 95 or more. Take 346 from General Sonhyeon in Jangan and go in. The captain stands in the middle, two archers come after a minute.
2. Die. After 15 seconds the character stands alive in front of the general. Go in again and defeat the captain, or survive for 10 minutes.
3. Go in with a job outfit. The general refuses with a text. Go in with a trade transport: the refusal of a gate appears.
4. Take 349, use the bell in the wrong place and then at the described one. The ghost comes.
   Use the bell again while the ghost stands there: nothing comes. Kill it: no experience and no loot, only the fragment.
5. Take 351 and set a trap next to a Bone General. The trap does not go into the bag of a pet.
6. Take 352 and begin the ritual. The scene plays for 12 seconds and then the loading screen comes. Leave, begin again and press Escape: the loading screen comes at once. Hit the ghost without and with the berserk mode. When it falls, turn the camera: its fragment lies where the ghost stood, which can be right behind your own character. Pick it up. Only then does the way back begin, 15 seconds later. The server log says "A monster leaves a quest item" with the place.
7. Finish 353. The name of the rank and the berserk look change. A second player nearby sees the new look too. Reconnect: it stays.
8. Repeat the beginning of the chain with a European character and quest 360 in Constantinople.
