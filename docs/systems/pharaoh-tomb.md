# Pharaoh's Tomb

Switch: `pharaoh-tomb` under `[game.systems]`, on by default. The tomb has three depths: novice, expert and master. Each party gets its own copy of the map, with monsters that stand there from the start. The machinery for copies is the one of [dungeon calls](dungeon-calls.md) and works without the switches `dungeon-calls` and `battlefield-of-infinity`.

The area `Pharaoh` must be 1 in `configs/cluster/region_bind_assoc.toml`. The shipped file has it. A depth whose map or monsters are missing stays closed, and the log says why.

## Messages

| ID | Direction | Layout | Evidence | Address |
| --- | --- | --- | --- | --- |
| `705A` | client | u32 building, u8 2, u32 gate 165 to 167 | read, the ordinary travel request | known before |
| `B05A` | server | 1; or 2, u16 code | read | known before |
| `B045` | server | For building 25593 only: u8 1, u32 building, u8 count, count times (u8, u8), u64 menu. No tax | read, see [below](#the-entries-in-the-menu) | `00DC6A3F` to `00DC6B8A` |
| `300C` | server, unasked | u16 `0C1B`, u16 world 57 to 59 | read. "Party master chooses %s difficulty." The client looks up the name of the world | `00DA089E` |
| `300C` | server, unasked | u16 `0C1A`, u8 minutes | read, see [dungeon calls](dungeon-calls.md) | `00D9E880` |

Codes in `B05A` (hexadecimal): `1C2A` no party, `1C28` the leader has not entered or chose another depth, `1C27` no entry left today, `1C2C` level, `1C25` full, `1C45` the copy closed, `0004` too far from the building.

## The entries in the menu

The reader of `B045` (`00DC6520`) compares the name of the building with `STORE_TOMB_GATE_IN`. For this one building it reads a block in front of the menu, in the place where the temple gates have their two numbers.

- **Read:** the count, then two bytes for each entry. The client adds the two into an array of five on its stack (`00DC6B2B`) and does not check the count. Then it copies the count and the five sums to `+42BC` of `019E25A0`. More than five would write behind the array, so the server refuses to send them.
- **Read:** the window (`00D25F2E` and after) numbers its lines from 1. A line can be chosen only if the count is not 0 and reaches its number (`00D25FA1` to `00D25FC7`). Its text is "%s (%s : %d)" with "Remaining turns" and the sum. Without the block the client reads the menu as the count, and all depths are grey.
- **Inferred:** the first number are the free entries and the second those from tickets. The server sends 0 for the second.

The server sends three entries, for gates 165, 166 and 167: what this character has left today. They come from `character_dungeon_entries`, so the answer waits for the database:

- Each click (`7045`) gets exactly one `B045`, in the order of the clicks. A new click before the answer refuses the old one first. Closing the window refuses it too.
- The menu is sent only if the player is still there and near the building.
- If the database fails, or needs more than 3 seconds (local choice), the answer is the ordinary refusal. The player can click again.

A Rust client needs the shared crates of this revision. An older one misreads the `B045` of this building. Nothing else changes for it.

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

- How long a copy really lasts and how many monsters a nest has.
- No waiting time before coming back is evidenced. The text `1C32` (`UIIT_MGS_ERR_GOD_LIMIT_TIME`, `00CD8711`) belongs to the settings of the [Forgotten World](forgotten-world.md). The groups `GROUP_PHARAOH_*` allow coming back and count two entries, and have no key for a time. So the server lets players back at once.
- The premium tickets for more entries. The settings name them, but not what they cost or how they are used.
- The groups of the tomb do not have the key `CONTROL_NOTIFY_SPAWN_UNIQUE_MONSTER_MSG`, which 42 others turn on. What it changes is unknown. The gods have rarity 8, so the server announces them like every unique, when they appear and when they fall, and only to the players in the copy (`game/unique.rs`).
- The shrines of Selkis, Neith, Anubis, Isis, Haroeris and Seth belong to the [Egypt temple](egypt-temple.md), not to the tomb.

## Quests

| Quests | Task | State |
| --- | --- | --- |
| 540 to 551 | The hearts of the five gods and samples of six kinds of monsters, novice | Offered after 539 |
| 574 to 578, 585 to 589, 598 to 602 | Ten of one god, again and again | Offered |
| 643 to 666 | The Ostracons, expert and master | Offered after the [Test Arena](test-arena.md) |

- 540 to 544 and the 15 hunts are only offered in a party that shares experience and items. The speech says so. The party is not asked for again at the end.
- The quest table names the tomb, but not the monsters. They come from the objectives and the speeches. `tools/more_quests.py` has the list.
- The ordinary monsters of expert and master are elites by their own data, so elites count here. Elsewhere they do not.
- Quest objects always drop. This is the local rule for all quests. The chances are not in the client data.
- **The chain.** The client data links 659 (Chinese) and 663 (European) to 359 and 373, the last quests of the [Test Arena](test-arena.md). 660 and 664 give berserk level 3, 662 and 666 level 4. With the switch `test-arena` off the chain cannot be started.
- 552 to 558 are quests of the [temple shrines](egypt-temple.md).
- 663 to 666 name an NPC `NPC_EU_GENARAL` that does not exist. Their texts name General Ratchel, so the server uses `NPC_EU_GENERAL`.

## Test with the official client

1. Go to the building of the tomb in the Valley of Kings with one character at level 100 or more. Its menu lists the three depths, each with "Remaining turns : 2". Double-click the building, and click it and at once another NPC. Every NPC must still answer. Without a party the entry is refused with a text.
2. Form a party of two. The member tries first and is refused. The leader enters novice. The member reads "Party master chooses ... difficulty".
3. The member tries expert and is refused, then enters novice. Both see each other and the same monsters.
4. The member leaves through the gate next to the arrival. The building now shows one turn less for this depth. The member enters again. The third time on the same day is refused.
5. Take 540 without shared items. It is refused with a text. Share both, take it and kill the Sphinx.
6. Reconnect inside. The character stands in front of the tomb.
7. Set `minutes = 6` and restart. The warning comes at 5 minutes. At the end everybody is outside.
