# Pharaoh's Tomb

Switch: `pharaoh-tomb` under `[game.systems]`, on by default. The tomb has three depths: novice, expert and master. Each party gets its own copy of the map, with monsters that stand there from the start. The machinery for copies is the one of [dungeon calls](dungeon-calls.md) and works without the switches `dungeon-calls` and `battlefield-of-infinity`.

The area `Pharaoh` must be 1 in `configs/cluster/region_bind_assoc.toml`. The shipped file has it. A depth whose map or monsters are missing stays closed, and the log says why.

## Messages

| ID | Direction | Layout | Evidence | Address |
| --- | --- | --- | --- | --- |
| `705A` | client | u32 building, u8 2, u32 gate 165 to 167 | read, the ordinary travel request | known before |
| `B05A` | server | 1; or 2, u16 code | read | known before |
| `300C` | server, unasked | u16 `0C1B`, u16 world 57 to 59 | read. "Party master chooses %s difficulty." The client looks up the name of the world | `00DA089E` |
| `300C` | server, unasked | u16 `0C1A`, u8 minutes | read, see [dungeon calls](dungeon-calls.md) | `00D9E880` |

Codes in `B05A` (hexadecimal): `1C2A` no party, `1C28` the leader has not entered or chose another depth, `1C27` no entry left today, `1C2C` level, `1C25` full, `1C45` the copy closed, `0004` too far from the building.

## What the game data says

| | Novice | Expert | Master |
| --- | --- | --- | --- |
| World in `gameworlddata.txt` | 57 | 58 | 59 |
| Gate in | 165 | 166 | 167 |
| Arrival, region | 29631 | 31423 | 31410 |
| Gates out, buildings | 165, 168 (26987, 26990) | 166, 169 (26988, 26991) | 167, 170 (26989, 26992) |
| Regions | 36 | 42 | 42 |
| Nests and gods | 25 and 5 | 25 and 5 | 25 and 5 |

- The entrance is the building of gate 164 (25593) in the Valley of Kings, region 19019. It is free.
- Current level 100 or more for all three depths. The battlefields use the highest level instead.
- At most 8 players in a copy and 200 copies of each depth. Two entries a day. Coming back is allowed.
- No job outfit, no riding, no trade transport, no monsters for parties.
- Warnings 30, 10 and 5 minutes before the end.
- The five gods (32752 to 32766) are Sphinx, Sekhmet, Nephthys, Horus and Osiris. A dead one would return after three hours.
- The heights of the monsters in `npcpos.txt` are loose, up to 230 above the floor. The server puts monsters on the terrain. The floor under Osiris is the same in all three depths. A test walks the maps like a player and reaches all monsters and both gates out from the arrival.
- The client texts say that a party of two or more can enter, that the leader goes first and chooses the depth, and that leaving costs an entry.

## Rules

- The player stands next to the building and chooses a depth. The leader opens the copy, the members follow into it. A member who is there before the leader or chooses another depth is refused.
- The party does not need shared experience and items for entering. Some [quests](#quests) ask for it.
- Whoever left may come back into the same copy for another entry of the day.
- Both gates out lead to the building in the Valley of Kings. Return scrolls and a logout work too.
- A new leader changes nothing: the copy belongs to the party. Whoever leaves the party is sent back in front of the tomb. If the party is gone, the players inside may finish.
- After a lost connection the player is in front of the tomb and can go in again for another entry.
- Dead players use the normal revival. When the copy ends they arrive outside still dead.
- Monsters only appear near players of the same copy. Nothing of the tomb stands in the open world.
- The day of the entry limit and all other rules are those of [dungeon calls](dungeon-calls.md).

## Local choices

- **Time.** A copy lasts 120 minutes. The data has the warnings, but not the time. Another value from 1 to 180 is possible:

  ```toml
  [game.dungeons.pharaoh-tomb]
  minutes = 120
  ```

- **Gods.** One of each in a copy, once. The limit of 180 minutes is the time after which one would return.
- **Monsters of a nest.** The number is the setting `spawner.amount`, as everywhere. The data does not have it.
- An empty copy closes after 5 minutes. Until then the leader cannot choose another depth.

## Inferred

- The two entries count for each depth on its own, because each has its own settings group.
- An entry is counted on the way in. The text says that leaving reduces the remaining ones, which gives the same result for a player who comes back.
- The members get the notice about the depth when the leader enters.

## Not built or unknown

- How long a copy really lasts, how many monsters a nest has, and the waiting time before coming back. The client has a text for such a time (`1C32`), but no number was found. The server lets players back at once.
- The premium tickets for more entries. The settings name them, but not what they cost or how they are used.
- An announcement when a god dies. The texts for it were not found.
- The shrines of Selkis, Neith, Anubis, Isis, Haroeris and Seth belong to the [Egypt temple](egypt-temple.md), not to the tomb.

## Quests

| Quests | Task | State |
| --- | --- | --- |
| 540 to 551 | The hearts of the five gods and samples of six kinds of monsters, novice | Offered after 539 |
| 574 to 578, 585 to 589, 598 to 602 | Ten of one god, again and again | Offered |
| 643 to 666 | The Ostracons, expert and master | Rules are there, but the chain is locked |

- 540 to 544 and the 15 hunts are only offered in a party that shares experience and items. The speech says so. The party is not asked for again at the end.
- The quest table names the tomb, but not the monsters. They come from the objectives and the speeches. `tools/more_quests.py` has the list.
- The ordinary monsters of expert and master are elites by their own data, so elites count here. Elsewhere they do not.
- Quest objects always drop. This is the local rule for all quests. The chances are not in the client data.
- **The locked chain.** The client data links 659 (Chinese) and 663 (European) to 359 and 373, the last quests of the Test Arena. Those have no rules. The table `AFTER` in `tools/more_quests.py` holds these two links. Without them the whole chain can be played, but that is a decision for the owner.
- 552 to 558 are quests of the temple shrines and stay out.
- 663 to 666 name an NPC `NPC_EU_GENARAL` that does not exist. Their texts name General Ratchel, so the server uses `NPC_EU_GENERAL`.

## Test with the official client

1. Go to the building of the tomb in the Valley of Kings with one character at level 100 or more. Its menu lists the three depths. Without a party the entry is refused with a text.
2. Form a party of two. The member tries first and is refused. The leader enters novice. The member reads "Party master chooses ... difficulty".
3. The member tries expert and is refused, then enters novice. Both see each other and the same monsters.
4. The member leaves through the gate next to the arrival and enters again. The third time on the same day is refused.
5. Take 540 without shared items. It is refused with a text. Share both, take it and kill the Sphinx.
6. Reconnect inside. The character stands in front of the tomb.
7. Set `minutes = 6` and restart. The warning comes at 5 minutes. At the end everybody is outside.
