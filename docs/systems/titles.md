# Titles

Switch: `titles` under `[game.systems]`, on by default. While it is off, the server ignores `7602`, sends no list and shows no title. Stored titles stay.

A character earns a title with an achievement, or gets one from a crest item for some days, and wears one title in front of the name. Academy and honour ranks are something else and are not touched here.

## Messages

| ID | Direction | Layout | Evidence | Client |
| --- | --- | --- | --- | --- |
| `7602` wear | request | u8 1, u32 title, 0 for none | Read from the client | `00F63DB0`, `00F63CB0` |
| `7602` link | request | u8 2, u8 chat kind, text recipient (kind 2 only), u8 count, u32 title each | Read from the client | `00A74140` |
| `B602` worn | sent | u8 1, u32 object, u32 title | Read from the client | `00DDC930` |
| `B602` linked | sent | u8 2, u8 1, u8 count, u32 title each | Read from the client | `00DDCA73` |
| `3601` gained | sent | u8 1, u32 title, u8 ends, u32 seconds left if it ends | Read from the client | `00DDCB10` |
| `3601` lost | sent | u8 2, u32 title. The client takes the own title off if it was worn | Read from the client | `00DDCC5B` |
| `3601` list | sent | u8 4, u32 count, rows like "gained" | Read from the client | `01083350` |
| `3612` list | sent | u8 0, u8 count, rows of u32 achievement, u8 state (1 open, 2 complete), u8 count, rows of u32 condition and u64 amount | Read from the client | `00DD2D0A` |
| `3612` progress | sent | u8 1, u32 condition, u64 amount | Read from the client | `00DD2F9F` |
| `3612` completed | sent | u8 3, u32 achievement | Read from the client | `00DD33A0` |
| `3612` opened | sent | u8 5, u8 count, rows of u32 achievement and u32 condition | Read from the client | `00DD2CA0` |

The spawn of a player carries the worn title as the last u32 before the two final bytes (`00A12129`). `3601` kind 3 is kind 1 without a new name plate. `3612` kinds 2, 4 and 6 (condition done, expired, reset) are not used. `B602` has no layout for a refusal of a worn title.

## Achievement catalog

The 1.696 pack enables 32 achievements with 62 active conditions. Only 14 grant a title, including title 13 for the Styria Clash. The other 18 still need progress, a completion notification and a completed state on the next login. Keep disabled rows out, including the level 130 condition. The 288 entries in the title catalog alone grant no ownership.

| Achievement IDs | Minimum level | Requirement | Title ID |
| --- | ---: | --- | --- |
| 1, 2 | 1 | Use 20 HP or 20 MP potions, tracked separately by item type | None |
| 3, 4 | 1 | Spend or earn 100 million gold, tracked separately | 1 for spending only |
| 5–7 | 20 | Settle 10, 50, 100 consignments | 2 at 100 |
| 8–10 | 20 | Deliver 10, 50, 100 Target Trades | 3 at 100 |
| 11 | 1 | Reach level 120 | None |
| 13, 14 | 70, 80 | Kill BeakYung or Roc respectively | 5, 6 |
| 15–17 | 95 | Defeat the required Pharaoh bosses at each difficulty | 7 for advanced |
| 18 | 95 | Defeat all six Temple bosses | 8 |
| 19–22 | 105 | Complete the two Jupiter boss groups by difficulty | 9 for 20, 10 for 22 |
| 23–25 | 20 | Win 30, 100, 200 Battle Arena matches | 11 at 200 |
| 26–28 | 1 | Win 10, 30, 50 Fortress Wars | 12 at 50 |
| 29–31 | 20 | Win 30, 100, 200 Styria Clashes | 13 at 200 |
| 91, 92 | 1 | Defeat each of the five Vicious Shadows bosses once, then ten times | 136, 137 |

The agent reads requirements and rewards at startup. A kill needs the exact monster ID for the difficulty, so only encounters available in the world can be credited. Only Styria Clash can emit its win event. See [Styria Clash](styria.md) for registration, participation and settlement rules.

## Titles from items

Five more titles come from an item. Column 119 of the item names the code of the title. `reftitle.txt` marks these titles as ending (column 5) and has the time in column 6. The unit is not named. Minutes give 28 and 10 days.

| Item | Title | Time | Where the data has the item |
| --- | --- | --- | --- |
| 41315 Crest of Justice | 14 | 28 days | Shop of the survival arena |
| 41339 Crest of Courage | 15 | 28 days | the same |
| 41340 Crest of Protection | 16 | 28 days | the same |
| 41341 Crest of Charge | 17 | 28 days | the same |
| 44137 | 284 | 10 days | Recipe 165 of scroll 44116 |

The inventory loader treats the survival arena crests (`3/3/12/9`) and the crafted crest (`3/3/12/10`) as consumables. To check login, carry item 44137 in a bag slot and enter the world twice. Both times the bag should contain the same unused crest. Before the subtype was mapped, character selection failed with 61045.

The client sends the ordinary item use `704C` with slot and type and nothing after it, as for every item without a branch of its own in the writer. For the remaining titles no achievement, item, quest or other table of the client names a source.

## Rules

- A monster kill counts for the top contributor in the highest-damage party or the winning solo player, subject to the level requirement. Pet damage counts for the owner. Quests use the same kill event.
- A consignment counts when it is settled and a target trade when it is delivered, both after they were stored. Every arena type counts, for each member of the winning side who did not leave.
- Progress and title are stored in one transaction. The client hears of them after the commit.
- Only an owned title is worn or linked. The database refuses a foreign one too. A wrong request gets no reply.
- Everybody who sees the player gets the change. Later arrivals get it with the spawn.
- The client drops progress for an achievement that is in none of its lists, and logs an assertion (`00DD2CA0`). Lists and newly opened achievements therefore go first. What is stored during a teleport comes with the lists of the next world.
- After a failed or unknown write the server reads the stored titles again and sends the lists again.
- At most three titles in a chat line. They follow the same rules as [item links](item-links.md).
- **Crest items.** Title and item change in one transaction, and the bag is locked until its result is known. The time runs by the clock, also offline. When it ends, the title goes from the list, and everybody nearby sees the name without it. The database clears it at the next login at the latest.
- Titles go with the character when it is deleted.

## Local choices

- All conditions of an achievement are needed.
- While the initial read is pending, group deeds by character entity and event type. Check level milestones on login and level changes. Other events count going forward from saved progress.
- Count successful gameplay purchases, fees, NPC sales, rewards and monster gold pickups. Count receipts and payments independently even in one tick. Exclude starting balances, bank moves, GM changes, transfers, player sales, refunds and player-dropped gold.
- A Fortress War win goes to participating members of the victorious guild still present when settlement succeeds. Conquests, allies and aborted wars give no credit.
- Only accepted doses of the configured HP and MP item types count. A refill, rejected use or later healing tick gives no additional credit.
- A crest is refused with `183E` and stays in the bag while the character still has its title. So nobody loses the rest of a running one.
- At most four selections of a player wait for the database. Titles that could not be read are read again after ten seconds.

## Inferred

- The time of an ending title is in minutes.
- That several conditions belong together follows from the names of the achievements. The data has no field for it.
- The third column of `refachievementconditionmonster.txt` is always 255. It is read as "any rank of the monster".

## Unknown

- Whether other party members should get the kill. The client data does not say.
- `refmagicoptbytitle.txt` names a bonus for some titles. Of the titles that can be earned, only 137 has one (option 644, value 5). The server gives no bonus.

## Migration

`20261229000010_titles.sql` adds `character_titles`, `character_worn_title` and `character_title_progress`. `20261231231000_title_end.sql` adds the end of a title.

## Test with the official client

1. Log in A at level 70 or higher and open the title window. Achievement 13 is open with 0 of 1.
2. A kills monster 14839 with the last blow. A message appears, and title 5 is in the list.
3. A wears the title. B next to A sees it in front of the name. A takes it off, and it disappears for both.
4. A wears it again and logs out and in. The title is still worn, and B sees it when A appears.
5. A walks through a gate and opens the window again. The list is complete.
6. A links the title in chat. B sees its name in the line.
7. B at a level below 70 kills the same monster. Nothing is counted.
8. Give A item 41315 and use it. One item is gone, a message names the title, and the window shows 28 days. Use a second one: it stays in the bag. Set `expires_at` of the row to a moment that has passed and log in: the title is gone.
