# Closed places

Every gate (`TeleportData.txt`, `TeleportLink.txt`) and every world (`gameworlddata.txt`) of the 1.696 client, compared with what the server opens. The highest level is 110. A place is open, or it stands here with the reason.

Levels and monsters are **read** from the client's files: `npcpos.txt`, the character data, `gameworldconfigdata.txt` and the floors in `Data.pk2`. Nothing on this page has been tested with the official client.

## Opened with this page

| Place | Gates | Level | What is there | Where |
| --- | --- | --- | --- | --- |
| Dimensional desert | 357, 358 | 91 | 1,160 places of monsters from level 91 to 110 | [Below](#dimensional-desert) |
| Cave of Discipline | none, the manager of a fortress | none | 48 places of strong monsters and 37 of uniques, level 60 to 105 | [Fortress war](fortress-war.md#cave-of-discipline) |
| Haroeris | its portal in the Egypt temple | 105 | The god itself, and quests 556 to 558 | [Egypt temple](egypt-temple.md#local-choices) |

## Closed for characters up to level 110

| Place | Gates and worlds | What the data has | Why it is closed |
| --- | --- | --- | --- |
| Tomb of Qin-Shi, levels 5 and 6 | Gates 131, 136 to 141. Worlds 14, 15 | 9 monsters, level 90 to 100 | No link leads in, see [below](#levels-5-and-6-of-the-tomb) |
| Battlefield of Infinity | Gates 228 to 235. Worlds 99 to 106, 108 to 111 | Rooms, no waves | Built. Each one opens when its waves are written into the configuration, see [its page](battlefield-of-infinity.md) |
| Solo and party rooms | Worlds 95 to 98 | Names only | No gate, no monsters |
| Low dimensional desert | World 145 | A name on the map, "LV 49~70" | Its guide is switched off in the character data, and it has no gate |
| Season worlds | Worlds 129 to 131 | Event areas in Europe, Karakoram and Niya | No gate and no way in |
| Front of Mount Roc | Gates 161, 163. World 41 | Two gates | No link. The peak behind gate 162 is open with its key |
| Venefica's dungeon | Worlds 146, 147 | Names only | No gate |
| Other quest worlds | Worlds 11 to 13, 19 to 28, 30, 31. Worlds 10 and 16 to 18 are [fights of a party for a quest](quest-fights.md) | Names only | No gate. No file ties a quest to a world |
| Capture the flag of the season | Gates 200 to 203. World 62 | Four starting places | No link and no manager |
| Ghost and rock events | Gates 204, 205. Worlds 85, 119 | Two starting places | No link, no rules |
| War of the job unions | Gates 236, 237. World 107 | Two starting places | No link leads in, no rules |
| Guild training | World 120 | A name and 32 players | No gate |
| Guild tournament | Gates 360 to 371. Worlds 139 to 144 | Twelve starting places | No link, no rules |
| Random match | World 29 | 16 players | No gate |
| Second set of temple shrines | Worlds 121 to 127 | The same shrines again | The temple uses the first set |
| Donwhang, Samarkand, Heukmakdan and Evil Order fortress | Gates 142, 143, 150 to 152. Worlds 3, 6, 8, 9 | Places without an owner | Not active in `siegefortress.txt` |
| GM room, prison | Regions 8017, 8018. Worlds 91, 92 | No monsters | Not for players |

The battle arenas (182 to 199), the survival arenas (266 to 329), the Forgotten World, the Test Arena, the Dungeon of Vicious Shadows (340, 341), the Pharaoh's Tomb and the event cave of [Capture the Flag](capture-the-flag.md) (region 8009) are entered through their own systems and are open.

## Closed because of the level

| Place | Gates | Service from | Monsters |
| --- | --- | ---: | --- |
| Field of Jupiter | 207, 208. World 90 | 111, for players from 106 | 111 to 120. Open from a highest level of 111, see [Jupiter](jupiter.md) |
| Temple of Jupiter | 209 to 224. Worlds 86 to 89, 93, 94 | 111 | 111 to 120. Open from a highest level of 111, see [its page](jupiter-temple.md) |
| Baghdad and its fields | 238 to 244 | 121, for players from 116 | 121 to 130. Open from a highest level of 121, see [Arabia](arabia.md) |
| Baghdad dungeon, Kalia Hideout | 245 to 249. Worlds 112, 113 | 121 | 123 to 125. Open from a highest level of 121, see [their page](arabia-dungeon.md) |
| Sky Temple (Shambhala) and Temple of Destruction | 348 to 351, 353, 359. Worlds 132 to 134 | 125 and 131 | 131 to 190. Open from a highest level of 125 and 131, see [Sky Temple](sky-temple.md) |
| Shadow Temple of Shambhala | World 135 | No gate | A ticket of the item mall leads there |
| Secret tomb | 354 to 356. Worlds 136, 137 | 125 | 150 to 170 |

Except for Jupiter, Arabia and the Sky Temple, their areas are 0 in `configs/cluster/region_bind_assoc.toml`. A gate whose link is in service above the highest level of the server offers no way.

## Dimensional desert

One open world, 138, without copies. The server needs `DIMENSIONAL_DESERT_FIELD = 1` in `configs/cluster/region_bind_assoc.toml`. The shipped file has it.

- **Way in.** Retired General Hasim (44022) in Samarkand, region 25480 at 1777, 1144. The way is free and needs level 91 (link 357 to 358). **Read.**
- **Way out.** The gate at the arrival, region 24300 (358 to 357), a return scroll, or a reverse scroll. Two places of the client's reverse list belong to it.
- **Monsters.** `npcpos.txt` places seven groups for the levels 49 to 140 on top of each other, about 580 places each. The server uses the two groups that the gate and the level limit leave: 91 to 99 and 101 to 110. With a higher limit the next groups appear by themselves. This rule is a **local choice**, in `silkroad-agent/src/game/desert.rs`. A server whose highest level is below 91 has no way in.
- **Otherwise** it is like every other field: parties, drops, death, the return town, and the same place after signing in again.

### Test with the official client

1. With level 90 talk to Hasim and choose the way. A text must say that the level is too low.
2. With level 91 go in. The loading screen ends in the desert, and the monsters have level 91 to 110.
3. Let a second player follow. Both must see each other. Fight in a party.
4. Sign out and in. The character stands in the same place.
5. Die and return to town. Go in again and leave through the gate at the arrival.

## Levels 5 and 6 of the tomb

- **Read.** Building 23280 stands on level 4 (gate 131), and level 5 has an arrival place (gate 136). No row of `TeleportLink.txt` leads from 131, 141 or 136, or to 136 to 141. Only the four buildings on level 6 (137 to 140) have links, back to gates 59, 135, 126 and 56 on levels 2, 4, 3 and 1. Level 6 has no arrival place. Worlds 14 and 15 allow 5 copies of 500 players.
- **Read.** `UIIT_TQ_F4_TELEPORT_OPEN` and `_CLOSE` say that the gate of the Sarin tribe has opened and closed, for everybody and without a name or a time (`00DA07B8`, `00DA082B`). So something opens the gate for a while.
- **Not in the client:** what opens it, for how long, who may enter, and how a player gets from level 5 to 6.
- **What it would take.** A decision of the owner on these four points. Quest 294 already shows level 5 to a party in a copy of its own. The monsters (14833 to 14836 and 14838 on level 5, 14837, 14829, 14839 and 14806 on level 6) and the floors are there. The engine for copies can hold them.
