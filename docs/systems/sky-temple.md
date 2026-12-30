# Sky Temple

Shambhala and the Temple of Destruction: three open areas with monsters from level 131 to 175, four unique monsters up to level 190, and 26 quests. For servers whose highest level is 125 or more (`max-level` under `[game]`).

**Read** means: from the 1.696 client's files. **Local** means: our own choice.

## The three areas

| Area | World | From level | Way in | Monsters |
| --- | ---: | ---: | --- | --- |
| Ice Temple, `OTHER_SKYTEMPLE_A` | 132 | 125 | Mortifying Monk (gate 348) in Taklamakan, region 27011 | 131 to 135 |
| Fire Temple, `OTHER_SKYTEMPLE_B` | 133 | 131 | The same monk | 136 to 140 |
| Temple of Destruction, `OTHER_SKYTEMPLE_C` | 134 | 131 | Ancient Prophet in Baghdad (43990, gate 353) and in Hotan (43996, gate 359) | 170 to 175 |

- **Read.** 72 outdoor regions each. They are worlds of their own, without copies, a limit of players or a time limit, so everybody meets there. The ways are free. The gem at the arrival leads back: from the two parts of Shambhala to the monk, from the Temple of Destruction to Baghdad or Hotan.
- **Read.** The links to the Temple of Destruction say level 125, but its world asks for 131 (`gameworldconfigdata.txt`). The server uses 131 and answers like at the field of Jupiter.
- **Local.** The areas are 1 in `configs/cluster/region_bind_assoc.toml`. A server whose highest level is too low for an area does not load it, whatever the file says (`silkroad-agent/src/game/late_areas.rs`). Its quests are not offered either.

- **Read.** 351 places of monsters, all with ground below them. At 86 of them the height in the file is far from the ground. The server puts every monster on the ground.
- **Local.** No file has rules for these places, so each has the usual number of monsters, and a fallen one is replaced after one to three seconds.

## Unique monsters

All four stand in the Temple of Destruction.

| Monster | Level | Health | Region |
| --- | ---: | ---: | ---: |
| Reckless Big Spider, 43991 | 177 | 1,300,000,000 | 21982 |
| Devil of Lamp, 43992 | 180 | 1,700,000,000 | 22747 |
| Hell Khulood, 43993 | 185 | 2,100,000,000 | 21979 |
| Awakening Death Bone, 43994 | 190 | 2,100,000,000 | 22493 |

- **Read.** Places, levels and health.
- **Local.** Three to six hours until one comes back. No file has times for them, so they got those of the unique monsters of Arabia.
- The rows of Hell Khulood and Awakening Death Bone have the same health.

## Quests

1780 to 1805, with the codes `QNO_SKYTEMPLE_`. The rules come from `tools/more_quests.py`.

- **Read.** Levels, counts, people, texts and repeat limits. The three collections can be done three times.
- **Read, but only from the texts.** `Quest.txt` has no monster codes for these quests, so the monsters come from the names in the task texts. Every name fits exactly one monster. "All monsters" means all kinds of that area, without the four unique ones. The rewards come from the texts too, because `RefQuestReward.txt` has no rows.
- **Read.** The quest before is the one in brackets in the note, compared with the links of `QuestContentsData.txt`.
- They begin at level 131, 133 and 135. On a server with a highest level of 125 to 130 the Ice Temple is open, but there is no quest for it.
- The texts have no notice of their own for a waiting delivery, so the reminder is shown.
- **Local.** Every kill leaves a quest item, like in the other quests of the fields.

## Not built

- The Shadow Temple (`OTHER_SKYTEMPLE_D`, world 135). It has a ticket from the item mall and no gate.
- The secret tomb behind gates 354 to 356.
- Equipment from the Temple of Destruction. The tables end at monster level 140 (`configs/loot/level-tokens.ron`). The Ice and the Fire Temple lie below that and leave gear of degree 11.
- Helpers or phases of the four unique monsters. They fight with their ordinary attacks.

## Test with the official client

1. On a server with `max-level = 140`, open the list of the monk in Taklamakan with level 124. Both temples must be refused.
2. With level 125 enter the Ice Temple. With 130 the Fire Temple is refused, with 131 it opens.
3. Take the gem at the arrival. It leads back to the monk.
4. Talk to the Ancient Prophet in Hotan with level 131. The list has the Temple of Destruction. The way back offers Baghdad and Hotan.
5. Take quest 1780 from the Fortress Clerk in Hotan and hand it in to Commander Ru Long Hu. Quests 1781 and 1798 open.
6. Defeat what 1781 asks for. The counters go up. For 1798 any monster of the Ice Temple leaves an ice shard.
7. Sign out and in inside a temple. The character stands in the same place.

## Tried with the official client

December 30, 2026, on a server with `max-level = 140`:

- With level 130 the Fire Temple is refused ("Cannot transport because your level is too low") and the Ice Temple opens. With 135 all three areas open.
- Signing out and in inside the Ice Temple keeps the place.
- The gem in the Temple of Destruction offers Hotan and Baghdad, and leads to Hotan.
- Quest 1780 from the clerk to Ru Long Hu paid its 62,196,075 experience. After it 1781 and 1798 are offered.
- A Frozen Royal Guard counted for 1781 and left an ice shard, which counted for 1798 after picking it up.

Not tried: the four unique monsters, the gems of the two parts of Shambhala, handing in a hunting quest, fights in the Fire Temple and in the Temple of Destruction.
