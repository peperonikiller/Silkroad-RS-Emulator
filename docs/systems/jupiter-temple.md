# Temple of Jupiter

Switch: `jupiter-temple` under `[game.systems]`, on by default. Only for servers whose highest level is 111 or more. The building at the end of the [field of Jupiter](jupiter.md) leads into two places, the Hall of Worship and the Zealots Hideout below it. Each has three difficulties. Every party gets its own copy, on the machinery of the [Pharaoh's Tomb](pharaoh-tomb.md).

**Read** means: from the 1.696 client's files. **Local** means: our own choice.

## The six parts

| | Gate in | World | Level | Players | Entries a day | Copies | Monsters |
| --- | --- | --- | --- | --- | ---: | ---: | --- |
| Hall, beginner | 220 | 93 | any | alone or a party | 4 | 300 | 111 to 115 |
| Hall, intermediate | 210 | 86 | 111 | party | 3 | 100 | 111 to 113, The Earth |
| Hall, advanced | 211 | 88 | 113 | party | 3 | 100 | 113 to 115, The Earth, Yuno, Jupiter |
| Hideout, beginner | 221 | 94 | any | alone or a party | 4 | 300 | 116 to 120 |
| Hideout, intermediate | 212 | 87 | 116 | party | 3 | 100 | 116 to 118, Zielkiaxe |
| Hideout, advanced | 214 | 89 | 118 | party | 3 | 100 | 118 to 120, Zielkiaxe, Babilion, Baal |

All of this is **read** from `gameworlddata.txt`, `gameworldconfigdata.txt`, `teleportdata.txt` and `teleportlink.txt`, except for the split of the monsters.

- The entrance is the building of gate 209 (38729) in region 22219. It is free.
- At most 8 players in a copy. The leader goes in first and chooses the part. Coming back is allowed and costs another entry.
- Whoever enters a beginner part without a party has a copy of their own, and comes back to the same one.
- No job outfit, no riding, no trade transport. Monsters for parties only in the beginner parts.
- Warnings 30, 20, 10 and 5 minutes before the end.
- The building in the field has no link to gate 213, so the advanced hideout is entered through 214.
- All 25 people of the hall and the hideout, and the seven that came later, stand in every copy of their place.

`JUPITER_A` and `JUPITER_B` must be 1 in `configs/cluster/region_bind_assoc.toml`. The shipped file has it. A server with a lower highest level does not load them.

## Messages

The ones of the [tomb](pharaoh-tomb.md#messages), with one difference: `300C` with `0C1B`, "Party master chooses %s difficulty", is sent for the worlds 86 to 89 only. The client has no words for 93 and 94 and stops with "Wrong WorldID".

## Monsters by difficulty

`npcpos.txt` puts the monsters of all difficulties on the same ground and does not say which belongs where.

- **Read.** The codes that end in `_CLONE` are weaker and have no bosses. The quests of the beginner people ask for them only.
- **Local.** The others are pairs, for example Griffin (113) and Immortal Griffin (115). The stronger one stands in the advanced parts. This agrees with the lowest levels of the parts and with the quests: the people of the intermediate quests ask for one family, those of the advanced quests for the other. The list is `ADVANCED` in `instance/temple.rs`.

## Bosses and portals

The regions 8013, 8014 and 8015 are the rooms of The Earth, Yuno and Jupiter. No gate leads there. The client only has texts about portals that appear, and quest 930 says that Yuno is behind "the portal next to the altar".

**Local**, all of it:

- A portal stands at the altar of the hall, region 31980. It leads to The Earth. Nobody has to click it: whoever walks into it is taken along. Whoever stands there when it appears has to leave it first.
- Intermediate: when The Earth falls, a gate back to the field appears behind it.
- Advanced: The Earth opens the way to Yuno, Yuno the way to Jupiter, and Jupiter the gate back.
- Baal appears when Babilion falls.
- Every boss is there once in each copy and does not come back.

## Configuration

```toml
[game.systems]
jupiter-temple = true

# How long a copy stays open, 1 to 180 minutes. The client data has no value for it.
[game.dungeons.jupiter-temple]
minutes = 120
```

## Quests

85 quests: 920 to 924, 926 to 934, 939 to 948, 970 to 994 and 1006 to 1041. The rules come from `tools/more_quests.py`.

- **Read.** Levels, objectives, counts, texts, rewards and the quest before.
- `Quest.txt` has no monsters for 33 of them. They come from the names in the objectives and the speeches. **Local** are the kinds where the text is general: all three Soul statues for 970, both minotaurs for 975, both demons for 987, and both versions of The Earth and Zielkiaxe.
- 1032 lists the Gorgon as well, but its only objective is about the prophets, so only those count. 1030 and 1031 have a second objective without a text. It is left out.
- 995, a quest of the field, lists its three monsters in another order than its objectives. The server counted Guards as Surveillants until this change.

## Field equipment

The [level assignments](../../configs/loot/level-tokens.ron) use `rigid-lv101-110` through level 140 inclusive. Its general equipment roll uses degree 11 classes (31?33, subject to pack availability). The [boss assignments](../../configs/loot/encounters.ron) are separate. A live field drop above level 110 still needs verification.

## Not built

- The doors in the hall and the hideout (`STRUCTURE_JUPITER_*`, 38667 to 38711). The data has their places, but not what opens them. All ways are open.
- The words of Baal and the notices about the portals, `UIIT_STT_JUPITER_*`. No known message shows a text by its key.
- More entries with tickets.

## Tried with the official client

29 December 2026, client 1.696, two players on a local server with `max-level = 140`:

- The menu of the gate lists all six parts with their levels. The intermediate hall without a party was refused with the right message.
- One player alone entered the beginner's hall, saw Natal, Charles and the way out, and came back to the gate.
- In a party of two the leader opened the intermediate and later the advanced hall. The other player saw "Party master chooses Hall of Worship Advanced difficulty", was refused another difficulty, and then stood in the same copy as the leader.
- Walking into the portal at the altar led to The Earth's Room. The Earth stood there as a unique with its guards, and its health bar went down to about a fifth.
- Quest 970 from Natal was accepted and stood in the quest list with "Collect 100 Statue Fragments".

Not seen in the client, only covered by tests: the fall of a boss, the portals and gates that appear after it, Yuno, Jupiter, Babilion and Baal, the hideout, the end of a copy, and a finished quest of the temple.

## Test with the official client

1. On a server with `max-level = 140`, stand with level 111 at the temple gate and choose the beginner's Hall of Worship without a party. The loading screen ends in the hall. The way out leads back to the gate.
2. Enter again. Monsters that were defeated before are still missing or have just come back: it is the same copy.
3. Ask for the intermediate hall without a party. It must be refused. With a second player in a party the leader enters first, and then the other.
4. Walk to the altar at the end of the hall and into the portal. Defeat The Earth. The gate back appears behind it.
5. Take quest 947 from Will at the temple gate. It ends with Natal inside. Take 970 from Natal, and hunt for the fragments.
