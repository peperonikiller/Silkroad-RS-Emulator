# Titles

Switch: `titles` under `[game.systems]`, on by default. While it is off, the server ignores `7602`, sends no list and shows no title. Stored titles stay.

A character earns a title with an achievement and wears one title in front of the name. Academy and honour ranks are something else and are not touched here.

## Messages

| ID | Direction | Layout | Evidence | Client |
| --- | --- | --- | --- | --- |
| `7602` wear | request | u8 1, u32 title, 0 for none | Read from the client | `00F63DB0`, `00F63CB0` |
| `7602` link | request | u8 2, u8 chat kind, text recipient (kind 2 only), u8 count, u32 title each | Read from the client | `00A74140` |
| `B602` worn | sent | u8 1, u32 object, u32 title | Read from the client | `00DDC930` |
| `B602` linked | sent | u8 2, u8 1, u8 count, u32 title each | Read from the client | `00DDCA73` |
| `3601` gained | sent | u8 1, u32 title, u8 ends, u32 seconds left if it ends | Read from the client | `00DDCB10` |
| `3601` lost | sent | u8 2, u32 title. Not used | Read from the client | `00DDCC5B` |
| `3601` list | sent | u8 4, u32 count, rows like "gained" | Read from the client | `01083350` |
| `3612` list | sent | u8 0, u8 count, rows of u32 achievement, u8 state (1 open, 2 complete), u8 count, rows of u32 condition and u64 amount | Read from the client | `00DD2D0A` |
| `3612` progress | sent | u8 1, u32 condition, u64 amount | Read from the client | `00DD2F9F` |
| `3612` completed | sent | u8 3, u32 achievement | Read from the client | `00DD33A0` |
| `3612` opened | sent | u8 5, u8 count, rows of u32 achievement and u32 condition | Read from the client | `00DD2CA0` |

The spawn of a player carries the worn title as the last u32 before the two final bytes (`00A12129`). `3601` kind 3 is kind 1 without a new name plate. `3612` kinds 2, 4 and 6 (condition done, expired, reset) are not used. `B602` has no layout for a refusal of a worn title.

## Which titles exist

`reftitle.txt` in Media.pk2 has 288 titles. Only 14 of them are the reward of an achievement (`refachievementrewardtitle.txt`). The server reads the tables at the start. It grants a title when it can check every active condition of its achievement. The kinds are those of the client texts `UIIT_STT_ACHIEVE_TYPE_*`: 10 kills of one certain monster, 17 battle arena wins, 21 consignments and 22 target trades.

| Title | Achievement | From level | Condition |
| --- | --- | --- | --- |
| 2 | `NORMAL_INVESTMENT_TRADE_03` | 20 | 100 consignments settled |
| 3 | `NORMAL_TARGET_TRADE_03` | 20 | 100 target trades delivered |
| 5 | `UNIQUE_MOB_SNAKE_SLAYER` | 70 | monster 14839 once |
| 6 | `UNIQUE_MOB_ROC_HUNTER` | 80 | monster 3877 once |
| 7 | `UNIQUE_MOB_PHARAO_03` | 95 | five monsters, each once |
| 8 | `UNIQUE_MOB_TEMPLE` | 95 | six monsters, each once |
| 9, 10 | `UNIQUE_MOB_JUPITER_01`, `_02` | 105 | three monsters, each once |
| 11 | `MATCH_BATTLE_ARENA_03` | 20 | 200 battle arena matches won |
| 136, 137 | `REQ_BOSS_DUNGEON_01`, `_02` | 1 | five monsters, each once, or each ten times |

A title can only be earned where its monsters appear in the world of this server.

Not granted:

| Title | Condition in the data | Why |
| --- | --- | --- |
| 1 | 100,000,000 gold spent | The data does not say which payments count |
| 12 | 50 wins in the fortress war | The war is not finished |
| 13 | 200 wins in the Styria Clash | It does not exist here |
| all others | none | No condition in the data |

## Rules

- A kill counts for the player who struck the last blow, if that player has the level. Quests count kills the same way.
- A consignment counts when it is settled and a target trade when it is delivered, both after they were stored. Every arena type counts, for each member of the winning side who did not leave.
- Progress and title are stored in one transaction. The client hears of them after the commit.
- Only an owned title is worn or linked. The database refuses a foreign one too. A wrong request gets no reply.
- Everybody who sees the player gets the change. Later arrivals get it with the spawn.
- The client drops progress for an achievement that is in none of its lists, and logs an assertion (`00DD2CA0`). Lists and newly opened achievements therefore go first. What is stored during a teleport comes with the lists of the next world.
- After a failed or unknown write the server reads the stored titles again and sends the lists again.
- At most three titles in a chat line. They follow the same rules as [item links](item-links.md).
- Titles go with the character when it is deleted.

## Local choices

- All conditions of an achievement are needed.
- Kills in the first moment after login, before the titles are read, do not count. The same goes for the moment after a failed write.
- At most four selections of a player wait for the database. Titles that could not be read are read again after ten seconds.

## Inferred

- That several conditions belong together follows from the names of the achievements. The data has no field for it.
- The third column of `refachievementconditionmonster.txt` is always 255. It is read as "any rank of the monster".

## Unknown

- Whether other party members should get the kill. The client data does not say.
- `refmagicoptbytitle.txt` names a bonus for some titles. Of the titles that can be earned, only 137 has one (option 644, value 5). The server gives no bonus.

## Owner decisions

- Titles 1, 12 and 13. Recommended: leave them out until the matching systems count these events.
- A command for staff that gives a title. Recommended: none for now.

## Migration

`20261229000010_titles.sql` adds `character_titles`, `character_worn_title` and `character_title_progress`.

## Test with the official client

1. Log in A at level 70 or higher and open the title window. Achievement 13 is open with 0 of 1.
2. A kills monster 14839 with the last blow. A message appears, and title 5 is in the list.
3. A wears the title. B next to A sees it in front of the name. A takes it off, and it disappears for both.
4. A wears it again and logs out and in. The title is still worn, and B sees it when A appears.
5. A walks through a gate and opens the window again. The list is complete.
6. A links the title in chat. B sees its name in the line.
7. B at a level below 70 kills the same monster. Nothing is counted.
