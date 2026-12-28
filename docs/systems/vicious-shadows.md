# Dungeon of Vicious Shadows

Switch: `vicious-shadows` under `[game.systems]`, on by default. The Mysterious Priest leads a party into an own copy of the dungeon. Each entry costs a ticket. Inside, the party starts a clock of 30 minutes and releases up to five bosses at the sealing stones. The machinery for copies is the one of [dungeon calls](dungeon-calls.md).

The area `BOSS_DUNGEON` must be 1 in `configs/cluster/region_bind_assoc.toml`. The shipped file has it now. A server with an older file needs the line. The map is a dungeon map, so it also needs the switch `caves`. If the map or something in it is missing, the dungeon stays closed and the log says why. Nothing of this map stands in the open world.

Not tested with the official client yet.

## Messages

| ID | Direction | Layout | Evidence | Address |
| --- | --- | --- | --- | --- |
| `705A` | client | u32 priest, u8 2, u32 gate 341 | read | known before |
| `B05A` | server | 1; or 2, u16 code | read | known before |
| `766A` | client | u8 1 start; u8 2, u32 reference ID of the stone, release; u8 3 return | read | `00D2F365`, `00D2F403`, `00866E6D` |
| `B66A` | server | u8 kind, u8 1; or u8 kind, other u8, u16 code | read | `00E05DE0` |
| `366A` | server, unasked | u8 kind, then the fields below | read | `00E05E70` |
| `300C` | server, unasked | u16 `0C1B`, u16 world 128: "The party leader entered. Party members can enter now." | read | `00DA089E`, `00DA0DA0` |

| Kind of `366A` | Fields | Use |
| --- | --- | --- |
| 11 | u32 seconds, u8 running, u8 most releases, u8 released | Opens the window. Before the start the seconds are the time of play, because kind 13 counts down from them (`0102C260`) |
| 12 | u32 minutes | Starts by itself in so many minutes |
| 13 | none | Started |
| 14 | string player, u32 reference ID of the monster | "After five seconds" the monster appears. The client looks the reference up (`008FD0B0`) and adds one to its own count (`0102B280`) |
| 15 | u32 seconds | Sets the clock (`0102B930`). Not sent, because the client counts by itself |
| 16 | u32 minutes | Closes in so many minutes |
| 17 | none | Removes the window (`0086A240`). Without a window it does nothing |
| 21, 22 | none | Nobody can leave the party, nobody can be put out of it |

Codes of `B66A` (`0102BA80`, hexadecimal): `D406` only inside, `D407` world not found, `D408` monster not found, `D409` cannot begin, `D40A` not playing, `D40B` no more releases. None of them says that only the leader may do something.

Codes of `B05A` for this dungeon: `1C44` no ticket, `1C2B` job outfit, `1C2A` no party, `1C28` the leader has not entered, `1C2C` level, `1C25` full, `1C35` another copy, `1C45` over, `1C30` riding, `1C36` dead, `1C29` closed.

Menu bits of `B045` (`00D16A90`): 8 the way in, 3B start, 3C release, 3D return to the town.

## What the game data says

- World 128, `INS_BOSS_DUNGEON`: 100 copies, 8 players, 30 minutes of play, start by itself after 140 minutes, 5 releases.
- Notices 30, 20, 10, 5 and 1 minute before the start by itself, and 10, 5 and 1 minute before the end.
- The way: priest 42398 in seven towns, gate 340 to 341, region `801A`, level 70 and more. The current level counts.
- Tickets 42254, 42255 and 42422, in stacks of 50. An entry spends one, a second entry another one.
- Stones 42400 to 42404 for the bosses 42388 to 42392: Tiger Girl, Cerberus, Captain Ivy, Uruchi and Isyutaru, all of level 121. The Teleport Stone 42469 stands at the arrival.
- No job outfit, no riding, no trade transport, no free PvP cape. Nobody leaves the party inside, and nobody is put out of it.

## Rules

- The leader goes in first and opens the copy. The members follow at any priest, each with an own ticket.
- The ticket is taken in the same transaction as every used item. A refusal or a failed write costs nothing. If a player cannot go in although the ticket is gone, for example after a death or a lost connection in that moment, the next entry of this character is free. The server remembers that until it stops.
- Everybody inside can start the clock at the Sacrificed Slave, and release bosses at the stones while the clock runs. Requests from far away, from the dead, before the start and after the fifth release are refused and count nothing.
- The Teleport Stone leads back to the town where the player came from, and the player leaves the party with it, as the question of the client says.
- After a return scroll, rising in a town or a lost connection the player stands outside and may come back for another ticket, as long as the party has its copy. Everybody who arrives sees the time that is left and the number of releases.
- At the end everybody goes back to the town, the dead still dead, and the bosses disappear.
- A server stop ends all copies. Nobody is saved inside.
- The appearance and the death of a boss are announced only to the players in the copy.
- The [titles](titles.md) 136 and 137 count the five bosses, each once and each ten times, for the player who strikes the last blow.

## Local choices

- **Where a boss appears.** 5 seconds after the release, on the first free floor 40 units away from its stone. The data has no place.
- **The slave.** The Sacrificed Slave 42399 has the words about the start, but no place in the data. It stands 40 units from the arrival.
- **Drops.** A boss leaves gold and items like every unique of its level, and the materials that the unique with the same name leaves in the field (`configs/loot/vicious-shadows.ron`).
- **No helpers.** The bosses have no skill in the data that calls others, so they fight alone.
- **The same stone** can be used more than once.
- **Empty copy.** It closes after 5 minutes, as in the other dungeons. Then the leader opens a new one.
- **Party of two.** The text of the client asks for it. If the others leave, the last player may finish.

## Left out

- The way to a ticket. The Item Mall is deferred, so only a game master can give one.
- A ticket that is used from the bag instead of at the priest.

## Least certain

- Where the slave and the bosses stand on the official server.
- Whether the client keeps the window over a loading screen. The server closes it and opens it again.
- The English text of kind 14 names the monster first and the player second, and the Korean one the other way round. The client puts the player first, so the English sentence may read swapped.

## Test with the official client

1. Set `BOSS_DUNGEON = 1` and restart the agent. Give two characters of level 70 or more the item 42254, two pieces each.
2. Talk to the Mysterious Priest without a party, with a job outfit and without a ticket. A text explains each refusal and the ticket stays.
3. Form a party. The member asks first and is told that the leader has to go in. Then the leader enters: one ticket goes, and the member reads that the party can follow.
4. Look at the window with the clock and the releases. Both must see 30 minutes and 0 of 5.
5. Try to leave the party and to dismiss the member. Neither may work.
6. Use a stone before the start, then start at the slave. The clock runs for both.
7. Release a boss. The text comes at once, the boss after five seconds beside its stone. Kill it and look at the drops. Release five in all and try a sixth.
8. Disconnect one player and log in again. The character stands in the town and can go in for the second ticket. The clock must show the time that is left.
9. Return by the Teleport Stone. The player is in the town and in no party, and the window is gone.
10. Wait for the end of the 30 minutes. The texts come at 10, 5 and 1 minute, and everybody is sent out.
