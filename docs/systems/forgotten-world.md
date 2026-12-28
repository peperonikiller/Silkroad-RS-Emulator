# Forgotten World

Switch: `forgotten-world` under `[game.systems]`, on by default. A Dimension Hole opens a gate in a town. The gate leads the party of its owner into an own copy of one of 22 worlds. The machinery for copies is the one of [dungeon calls](dungeon-calls.md). The members come in by the recall pillar, so the switch `dungeon-calls` is needed too. Without it only the leader gets in.

The areas `GOD_TOGUI`, `GOD_FLAME`, `GOD_WRECK_OUT` and `GOD_WRECK_IN` must be 1 in `configs/cluster/region_bind_assoc.toml`. The shipped file has them now. A server with an older file needs the four lines. Flame Mountain is a dungeon map, so it also needs the switch `caves`. A world whose map or monsters are missing stays closed, its quests are not offered, and the log says why. Nothing of these maps stands in the open world.

Not tested with the official client yet.

## Messages

| ID | Direction | Layout | Evidence | Address |
| --- | --- | --- | --- | --- |
| `704C` | client | The ordinary item request: u8 slot, 4 bytes type, nothing behind it | read. The client asks for a confirmation first | `00888357` to `008883A3`, class 3/3/12 at `008872F5`, question at `00BBABA7` |
| `B04C` | server | The ordinary answer, or 2 and u16 code | read | `00CDE110` |
| spawn | server | Building 19076: the ordinary fields, then four u8, a string with the owner because the kind is 6, u32 item | read | `00D59CC0` |
| `B045` | server | For the gate of a hole: menu bit 1A, and the lines of the window behind the menu | read | `00DC6520`, `00DC79B7`, `00D1BC30` |
| `705A` | client | u32 gate, u8 3, u8 0 | read | `00D2DFBD` |
| `B05A` | server | 1; or 2, u16 code | read | known before |
| `7519` to `751D` | both | The calls of the recall pillar | read, see [dungeon calls](dungeon-calls.md) | |
| `300C` | server, unasked | u16 `0C1A`, u8 minutes | read | `00D9E880` |

- The client shows the gate only to the player whose name is in the spawn (`00D5B890`). The server checks the owner as well.
- A line of the window is a kind and its content: 0 the last place, 1 a text key, 2 a place. The server sends one line of kind 1, `UIIT_STT_GOD_TOGUI`, `_FLAME` or `_WRECK`. Its number, 0, comes back in `705A`.

Codes in `B04C` (hexadecimal): `C006` no party, `184F` not the leader, `1851` level, `184B` not in a town, `185B` the waiting time runs, `1852` not possible now, `1889` dead, `B406` job outfit or riding, `181E` another request is open, `1803` wrong item. `B05A` adds `1C33` for a missing party.

## What the game data says

| Item | Levels | World | Players |
| --- | --- | --- | --- |
| 33214 to 33219 | 35 to 50, 51 to 60, 61 to 70, one and two stars | Togui Village | 4 |
| 33220 to 33227 | 71 to 80, 81 to 90, one to four stars | Flame Mountain | 4, with three or four stars 8 |
| 33228 to 33235 | 91 to 100, 101 to 110, one to four stars | Shipwreck, inside for one and two stars, outside for three and four | 4, with three or four stars 8 |

- The current level counts, not the highest one.
- At most 50 copies of each world. All holes share a waiting time of 30 minutes.
- No job outfit, no riding, no trade transport, no free PvP cape, no monsters for parties.
- Warnings 60, 10 and 5 minutes before the end.
- The monsters of a difficulty end in its letters, for example `_A1`. The captains and rulers have one place each.
- Each map has an exit (33345) and recall pillars (33346).

## Rules

- The leader of a party uses the hole in a town. The hole is taken in the same transaction as every used item. The gate appears only when that is stored. A refusal or a failed write costs neither the hole nor the waiting time.
- If the player leaves while the item is taken, the gate stands there at the next login.
- Only the owner can use the gate, and only as the leader of the party. The first entry opens the copy.
- The leader calls the members at the recall pillar. They need the level, but no hole.
- The exit leads back to the place in front of the gate. Return scrolls work too. After a lost connection the player stands outside, and can go in again: the owner by the gate, the members by a call.
- Whoever leaves the party is sent out. If the party is gone, the players inside may finish.
- The gate goes with its copy. A server restart ends all copies, gates and waiting times. A gate that was not used is lost then, with its hole.
- Monsters appear once and do not come back, the rulers included. An announcement about a ruler goes only to the players in the same copy.

## Local choices

```toml
[game.dungeons.forgotten-world]
minutes = 120
gate-minutes = 10
pillar-chance = 0.002
```

- **Time.** The data has the warnings, but not the time. 1 to 180 minutes are possible.
- **Unused gate.** It goes after 10 minutes.
- **Empty copy.** It closes after 5 minutes, as in the other dungeons, and its gate goes too.
- **Where the holes come from.** The quest texts tell of Dimension Pillars, of Envy inside them and of the holes that Envy keeps. The data has these monsters, but no places and no chances. An ordinary monster of level 35 to 110 outdoors leaves a pillar with the chance above. The pillar leaves Envy, and Envy always leaves one hole of its level band with random stars. At most 50 stand at once, each for 10 minutes. `pillar-chance = 0` turns this off.
- **Arrival.** The point halfway between the exit and the pillar beside it.
- **Once.** That the ordinary monsters do not come back is a choice too. The number at each nest is `spawner.amount`.
- **Entries.** The data names no limit a day. The list of the pillar has a field for it and shows 1.

## Left out

- The doors inside the maps. The data has no places for them, and no door belongs to these maps: the only characters with `DOOR` in their code are 24143 and 24144 of the flag war.
- The end of a hole after 24 hours. The data of the hole items (33214 to 33235) gives difficulty, levels, players and the 30 minutes until the next one, but no such time. The client texts were searched for it too, without a result. An empty copy closes after 5 minutes, so nothing stays open for a day.
- The collection of talismans and its book, and the four quests about it.
- The notices of the places inside the maps. Their texts were not found in the client program.
- The Ghost Curse. It has no place in the data, so quest 806 stays out.

## Quests

93 of the 98 quests are offered: the five messengers from before and 88 new ones.

- **Not offered:** 717, 757, 784 and 799 need the talisman book, 806 the Ghost Curse.
- The marker of a hunt points at the person who takes the quest back, because the way in is a gate of the player's own.
- 726, 731, 738 and 764 let the player choose one weapon. The server lists only those of the own origin and gives the chosen one in the transaction that ends the quest.
- "Togui" in 720, 732, 741 and 753 means only the monster of that name.
- 750 asks for 35, as its speech and its objective say. One other line says 50.
- 788 counts every monster of the dungeon, as the task page says. Its speech names Ghost Wrecks.
- Quest objects always drop. This is the local rule for all quests.

## Least certain

- The way from the confirmation to `704C`. The function that writes the request adds nothing for this kind of item, but no capture was seen.
- The window of the gate: the menu bit and the one line are read from the code, but how the window looks is unknown.
- The arrival points. A test shows that they have a floor, not that they are the official ones.

## Test with the official client

1. Give a character of level 40 the hole 33214. Use it without a party, outside a town, and as a member. Each time a text explains the refusal and the hole stays.
2. Form a party of two and use the hole as the leader in Jangan. The hole goes and a gate stands there. The other player does not see it.
3. Open the gate. Its window has one line. Choose it. The leader stands in Togui Village beside the exit.
4. Use the pillar and call the member. Both see the same monsters.
5. Take 720 before, and kill Togui. The count must rise.
6. Leave by the exit, then go in again by the gate.
7. Reconnect inside. The character stands in front of the gate.
8. Use a second hole. The text about the waiting time comes.
9. Set `minutes = 6` and restart. The warning comes at 5 minutes. At the end everybody is outside and the gate is gone.
