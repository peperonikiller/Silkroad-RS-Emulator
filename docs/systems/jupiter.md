# Jupiter

The field of Jupiter with its camp, 780 nests of monsters from level 111 to 120 and 42 quests. For servers whose highest level is 111 or more (`max-level` under `[game]`). The [temple](jupiter-temple.md) behind the field has its own page.

**Read** means: from the 1.696 client's files. **Local** means: our own choice.

## The field

- **Read.** World 90, one open world without copies. 127 outdoor regions named `JUPITER_FIELD` in `RefRegion.txt`.
- **Way in, read.** Gate 207 in Constantinople, region 25158 at 1506, 27, to gate 208 in the camp, region 23498 at 253, 1519. Free, from level 106: `ENTER_LIMIT_CONDITION_LEVEL_MINIMUM_NUM` of `GROUP_JUPITER_FIELD`, and the text of the gate says the same. Below that the answer is `1C2C`. The way back has no minimum.
- **Read.** The 111 in the link is its service level. It belongs to the highest level of the server, not to the player.
- **Read.** The gate in the camp can be the return point. `TeleportData.txt` marks 208 as one.
- **Read.** The camp has eight people: Avrill 36187, Brandon 36188, Chrom 36189, Born 36190, Footco 36191, Titi 36192, and the two traders 39626 and 39627. Will 36218 stands at the temple gate, region 22219.
- **Read.** Kidemonas (40770, level 120), a unique, has eleven places here and stands at one of them at a time, see [the uniques of the later areas](arabia.md#unique-monsters).
- **Local.** `JUPITER_FIELD = 1` in `configs/cluster/region_bind_assoc.toml`. A server with a lower highest level does not load the area at all, whatever the file says (`silkroad-agent/src/game/late_areas.rs`). So it needs no memory there, and the quests are not offered.

## Quests

42 of the 127 quests with the codes `QNO_JUPITER_`: 915 to 919, 925, 935 to 938, 949 to 969 and 995 to 1005. The other 85 belong to the [temple](jupiter-temple.md#quests). The rules come from `tools/more_quests.py`.

- **Read.** Levels, objectives, counts, texts and rewards.
- **Read.** The quest before is the one in brackets in the note, for example "Series (Lost in the Temple of Jupiter)". It is compared with the links of `QuestContentsData.txt`. The link is missing for 964 only. Its note names the same quest as that of 963.
- **Read.** 995 to 1005 can be repeated without limit after the quest they belong to.
- **Local.** Three monster codes in `Quest.txt` do not exist: `MOB_JUPITER_GUARD`, `MOB_JUPITER_WATCH` and `MOB_JUPITER_BAAL_MODIFY_ WATCH`. The objectives have the names of `MOB_JUPITER_TEMPLE_GUARD`, `MOB_JUPITER_TEMPLE_WATCH` and `MOB_JUPITER_BAAL_MODIFY_WATCH`, so these count.
- **Local.** Every kill leaves a quest item, like in the other quests of the fields.

The job quests 826 and 876 ask for goods of monsters from level 111 to 120. The 26 kinds of the field with ordinary nests leave them.

## Not built

- Gear of its own degree: monsters from level 111 to 140 leave equipment of degree 11, like those from 101 to 110 (`configs/loot/level-tokens.ron`).

## Tried with the official client

On 29 December with a highest level of 140:

- With level 105 the gate says "Unable to move. Level requirement does not match." With level 110 it leads into the camp, and back to Constantinople.
- The people show their marks, and only for quests that the level allows. 916, 919 and 949 went from the offer to the reward. For 916 and 949 the counters were set close to the end, and the last kill or item was real.
- The quests were still there after signing out and in. A death led back to the return point. The camp gate was taken as a return point.
- Not tried: 915 from the start, the other 39 quests, a second player, Kidemonas.

## Test with the official client

1. On a server with `max-level = 140`, stand at the gate in Constantinople with level 105. The way into the field must be refused.
2. With level 106 or more take the way. The loading screen ends in the camp.
3. With level 111 take quest 915 from the general in Constantinople. It leads to Avrill, who then has 916. Defeat what it asks for. The counter goes up.
4. Take a collection, for example 949. The items lie in the bag and leave it at the end.
5. Sign out and in inside the field. The character stands in the same place with the same quests.
6. Go back through the gate.
