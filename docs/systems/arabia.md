# Arabia

Baghdad, the fields around it with 1,347 places of monsters from level 121 to 130, and 71 quests. For servers whose highest level is 121 or more (`max-level` under `[game]`). The party dungeon and the hideout of Kalia are [not built](#not-built) yet.

**Read** means: from the 1.696 client's files. **Local** means: our own choice.

## The land

- **Read.** World 1, the same open world as all other fields. 207 outdoor regions: `ARABIA_TOWN` and `ARABIA_FIELD_01` to `03` in `RefRegion.txt`.
- **Way in, read.** To gate 238 in Baghdad, region 22618 at 1075, 323: from Constantinople (gate 5) for 50,000 gold, and from both gates of Alexandria (175, 176) for 10,000 gold. From level 116. The ways back cost the same and have no minimum.
- **Read.** The 121 in these links is their service level. It belongs to the highest level of the server, not to the player.
- **Inside the city, read.** Gates 239 to 242 lead to each other, free.
- **To the thieves, read.** Gate 243 at the camp of the expeditionary force (region 22101) leads to gate 244 (region 20815) and back, free, from level 116.
- **Read.** Gate 238 can be the return point. A death in Baghdad or in the fields leads to the return point, like everywhere.
- **Read.** The city has a smith, a potion trader, a grocery trader, a stable, a guild manager, a warehouse, and the two traders for hunters and thieves. The smith and the grocery trader sell for both peoples.
- **Local.** The four areas are 1 in `configs/cluster/region_bind_assoc.toml`. A server with a lower highest level does not load them, whatever the file says (`silkroad-agent/src/game/late_areas.rs`). So they need no memory there, and the quests are not offered.

## Unique monsters

| Monster | Level | Where |
| --- | ---: | --- |
| Karkadann, 40769 | 123 | Eleven places around Baghdad |
| Mustafa, 40767 | 125 | Eleven places in the desert of the thieves |
| Kidemonas, 40770 | 120 | Eleven places in the [field of Jupiter](jupiter.md) |

- **Read.** The places, and three to six hours until one comes back.
- **Local.** Each stands at one of its places at a time, like the uniques of the lower levels (`world-uniques-1696.tsv`). Everybody reads when one appears and who defeated it.
- Harrison (41057, level 130) has one place, region 21325. No area has that region, so players cannot get there, and Harrison does not appear.

## Quests

71 of the 82 quests with the codes `QNO_AR_`: 1448 to 1505 (level 121 to 125) and 1752 to 1764 (level 126 to 130). The rules come from `tools/more_quests.py`.

- **Read.** Levels, objectives, counts, people, texts and repeat limits. "Repeatable (x2)" means that a character can do the quest twice.
- **Read, but only from the texts.** `RefQuestReward.txt` has no row for any of them. Experience, skill points and gold come from the task text of each quest. The later 13 say "Skill Exp" in English. The Korean text has the same words as for skill points, so they pay skill points.
- **Read.** The quest before is the one in brackets in the note, compared with the links of `QuestContentsData.txt`.
- **Read.** The client's window for a reward takes its numbers from the same table, so it has none to show. These quests keep the ordinary question at the end.
- **Local.** `QuestContentsData.txt` names four people with codes that do not exist: `NPC_AR_FARMER_1` to `3` and `NPC_AR_YAMAI`. The texts name the owner of the farm, his wife, his keeper and Yamain, so these are meant.
- **Local.** Scout Mallarun (40523) gives quest 1752 and has no place in the client data. The texts say "in the Arabia Coast". The scout stands beside Scout Nadamun, region 21594 at 960, 1330 (`local-quest-places.tsv`).
- **Local.** Every kill leaves a quest item, like in the other quests of the fields.

## Not built

- The Baghdad dungeon behind Kerim (gates 246, 247 and 249, world 112) and the hideout of Kalia (gates 245 and 248, world 113), with the quests 1506 to 1516. Their gates offer no way, and `ARABIA_DUNGEON` and `ARABIA_FIELD_02_BOSS` stay 0.
- Drops: monsters above level 110 leave no equipment yet. The tables end at 110.

## Test with the official client

1. On a server with `max-level = 140`, open the list of the gate in Constantinople or Alexandria with level 115. Baghdad must be refused.
2. With level 116 or more take the way. The loading screen ends in Baghdad, and the gold is gone.
3. Use the gates inside the city. Buy something from the smith.
4. With level 121 take quest 1448 from King Shahryar in the palace, and follow it to Sheherazade and the two ministers.
5. Take quest 1455 from Mujariun on the farm. Defeat what it asks for. The counters go up.
6. Take a collection and a delivery. The items lie in the bag and leave it at the end.
7. Set the return point in Baghdad, and die in the field. The character stands up there.
8. Sign out and in inside the field. The character stands in the same place with the same quests.

## Tried with the official client

On 2026-12-30, with one character of level 121 and `max-level = 140`:

- The list of the gate in Alexandria offers Baghdad for 10,000 gold. The way works and takes the gold. The map says "Baghdad".
- Quest 1448: the king gives it, Sheherazade takes it. The reward was 34,546,860 experience, 671 skill points and 47,050 gold, like the task text.
- Quest 1455: both counters went to 390 of 390 from kills. They were set to 389 beforehand. It was not handed in.
- Quest 1458: the wolves drop the masks, and the last one of 180 completed it (179 were given beforehand). The masks left the bag at the end, and quest 1463 opened.
- Quest 1463: the parcel went to Specialty Trader Abutalip in Baghdad, and the reward came.
- The gates inside the city list the other three, free. The smith opens his shop.
- The Desert Rift (gate 243) leads to the Phantom Desert.
- The main gate sets the return point. After a death in the field the character stands up in Baghdad.
- After a lost connection the character came back with the same quests.

Not tried: a character below level 116 or 121, buying, the way back through gate 244, the three uniques, the other quests.
