# Baghdad dungeon and hideout of Kalia

Switch: `arabia-dungeon` under `[game.systems]`, on by default. Only for servers whose highest level is 121 or more. Two places in [Arabia](arabia.md) where every party gets its own copy, on the machinery of the [Pharaoh's Tomb](pharaoh-tomb.md).

**Read** means: from the 1.696 client's files. **Local** means: our own choice.

## The two places

| | Baghdad dungeon | Hideout of Kalia |
| --- | --- | --- |
| World | 112 | 113 |
| Way in | Village Old Man Kerim (40489) in Baghdad, region 22106. Gate 249 to 246 | The rift 40796 at the end of the Phantom Desert, region 18769. Gate 245 to 248 |
| Way out | 40797 at the entrance (246), 40798 at the end (247) | 40799 at the entrance (248) |
| Regions | 82 to 86 from west to east, 91 to 94 from south to north | 8019 |
| Monsters | 235 places, level 123 to 125 | 21 thieves, then Kalia with five others |
| Bosses | Abshad Force High General (40416), Giant Overlord (40418) | Thief Boss Kalia (40415) |

For both, **read** from `gameworlddata.txt`, `gameworldconfigdata.txt`, `teleportdata.txt`, `teleportbuilding.txt` and `teleportlink.txt`:

- Level 121, only in a party, at most 8 players, 3 entries a day, 100 copies. Free.
- The leader goes in first. Coming back is allowed and costs another entry.
- No job outfit, no riding, no trade transport.
- Warnings 30, 20, 10 and 5 minutes before the end.
- Kerim is a person, not a building. The way stands in his conversation, like the one of the priest of the [Vicious Shadows](vicious-shadows.md).

**Local:**

- A copy stays open for 120 minutes. The data has only the warnings.
- The two bosses of the dungeon are there once in each copy and do not come back. All other monsters of the dungeon do.
- In the hideout nothing comes back.

`ARABIA_DUNGEON` and `ARABIA_FIELD_02_BOSS` must be 1 in `configs/cluster/region_bind_assoc.toml`. The shipped file has it. A server with a lower highest level does not load them.

## Kalia comes last

The client has two texts for the hideout, `UIIT_STT_MONG_BOSS_01` "Thieves have appeared. Defeat them." and `_02` "Kalia has appeared with her subordinates. Defeat Kalia." The program itself does not name them, so the server must have sent them. No known message shows a text by its key, so they are not shown.

- **Read.** The places: seven groups of three thieves around the hall, Kalia in the middle, and at the far end her two Teeth with three more thieves.
- **Local.** The seven groups stand there from the start. When the last of them falls, Kalia comes with her Teeth and the three thieves beside them.

## Messages

The ones of the [tomb](pharaoh-tomb.md#messages). `300C` with `0C1B`, "Party master chooses %s difficulty", is not sent, because there is only one difficulty.

## Configuration

```toml
[game.systems]
arabia-dungeon = true

# How long a copy stays open, 1 to 180 minutes. The client data has no value for it.
[game.dungeons.arabia-dungeon]
minutes = 120
```

## Quests

1506 to 1516. The rules come from `tools/more_quests.py`.

- 1506, Off with His Head!: defeat Kalia, for Secret Agent Sirun in the Phantom Desert. 1507 brings the news to Minister Mahmud. It follows 1506 by its note, without a link in `QuestContentsData.txt`.
- 1508 to 1516: collections for Kerim from every kind of monster in the dungeon. Without limit.
- **Read, but only from the texts.** The rewards, like those of the [other quests](arabia.md#quests) of Arabia.
- `Quest.txt` names three monsters with codes that do not exist: `MOB_AR_THIEF_BOSS`, `MOB_AR_TELBASTA2_ARMOR` and `MOB_AR_MAD_GENERAL_CLON`. The task texts name Kalia, the Steel Soldier and the Royal Officer.
- The mark on the map points at the way in. **Local.**

## Not built

- The tickets for more entries (`ITEM_*_DUNGEON_FREE_TICKET_ARABIA_DUNGEON`).
- The worlds 114 (Petra) and 115 (Garden). The client has no gates for them.
- Gear of its own degree: monsters from level 111 to 140 leave equipment of degree 11, like those from 101 to 110 (`configs/loot/level-tokens.ron`).

## Test with the official client

1. On a server with `max-level = 140`, talk to Kerim with level 121 and without a party. Choose the way into the dungeon. It must be refused.
2. Form a party of two. The member is refused until the leader has gone in. Then both stand in the same copy.
3. Take quest 1511 from Kerim. Defeat a Heavy Footman and pick up the essence. The counter goes up.
4. Leave through the gate at the entrance. The characters stand beside Kerim.
5. Take the rift at the end of the Phantom Desert as a party. Defeat all 21 thieves. Kalia comes with her two Teeth.
6. With quest 1506, defeat Kalia. Sirun pays, and 1507 opens.

## Tried with the official client

On 2026-12-30, with two characters of level 121, later 125, and `max-level = 140`:

- Kerim's conversation has "Talk to this person" and the way in. Without a party the client says "Party over 2 members are able to enter." In a party the member is refused until the leader has gone in.
- Both stood in the same copy, "Baghdad (Dungeon)". The monsters at the entrance attack at once.
- After a death the character stands up at the return point in Baghdad. The Reality Rift, the crystal at the entrance, leads back to Kerim.
- With level 121 Kerim offers no quest. They begin at level 123 to 125.
- With level 125 Sirun offers "Off with His Head!" and both took it.
- The Hideout Portal leads to Kalia's Hideout. 21 thieves stood there. After the last one the client said "[Thief Boss Kalia] has appeared", and she stood in the middle with five others behind her. She strikes back and stuns.
- She fell after about a quarter of an hour. The last blow is not in the log of the attacks, so it was probably a burn. It counted for the quest of the character who had fought. The other member, who only stood by, got nothing for theirs.
- The Hideout Portal inside leads back to the Phantom Desert, not far from Sirun.
- Sirun took the quest: "Quest completed", 234,173,558 experience and 242,500 gold, like the task text.

Not tried: the quests of Kerim, the bosses of the dungeon, quest 1507, the way out at the end of the dungeon, the time limit.
