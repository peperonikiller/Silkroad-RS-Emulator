# Capture the flag

Switch: `capture-the-flag` under `[game.systems]`, on by default. While it is off, the request is ignored and the menu of So-Ok has no entry.

The map is a dungeon, so the event also stays closed while `caves` is off. The log names it at the start.

Two teams fight for one flag in the cave of the event. Seen with two official 1.696 clients on Dec 30: registration refused outside the time, accepted, cancelled and accepted again, the camps of both teams with their clothes, the start, the timer, a draw without a flag and the way home. The guards, the key, the flag and the rewards have not been tried yet. The flag rule of the [battle arena](battle-arena.md) is a different game with the same engine, `silkroad-agent/src/game/arena`. Conditions, returning, logout and rewards are described there.

## Messages

All layouts were read completely from the client.

| ID | Direction | Layout | Client address |
| --- | --- | --- | --- |
| `74B2` | Request | empty. The client asks for level 20 first. NPC menu entry 38 | `00D2E18E` |
| `B045` | Reply | The byte after the menu mask: 1 shows "register", 2 shows "cancel" | `00D20A70` |
| `34B1` | Push | u8 code, see below. There is no `B4B2` | `00D9BB10`, `007695D0` |
| `7045` | Request | A click on the flag, a pole, a door or the key. The client walks closer than 240 units first and sends nothing else | `0087EF60`, `00885120` |
| `3013`, spawn | Push | The last team byte is the team in this event, see [battle arena](battle-arena.md#messages) | `00A121F6`, `00A0D860` |

| `34B1` | Fields | Meaning |
| --- | --- | --- |
| `02`, `0D`, `0E` | none | 10 minutes, 5 minutes, 1 minute until the start |
| `03` | none | Nothing visible. Not sent |
| `04` | none | Started |
| `05` | none | Hides the timer. Sent on the way home and to whoever leaves early |
| `08` | u16 | Compared with a stored 32-bit world ID, so it never matches here. Not sent |
| `09` | none | Ended, hides the timer |
| `0A` | u32 player | A bar of 5 seconds over this player. It is no mark for the carrier |
| `FF 00` | none | Registration changed. The client knows by itself whether it asked to register or to cancel |
| `FF 04`, `05`, `06` | none | Not available, level, cancelled |
| `FF 08` | none | The door is locked |
| `FF 09` | text | A player of the own team has the flag, for 60 seconds |
| `FF 0A` | none | The other team has the flag |
| `FF 0B` | u32 player, u8 team, text | Key taken and door open. Only this team shows it |
| `FF 0C` | none | Window for return or revival. Not sent |
| `FF 0E` | u32 ms | Elapsed time. The client subtracts this from 20 minutes. The server sends the staging countdown on entry and resets it to the remaining match time at the start of combat and on re-entry. |
| `FF 0F` | none | The flag was dropped |
| `FF 10` | u8 team, text | The flag was planted |
| `FF 11`, `16`, `17` | none | Won, lost, draw |
| `FF 12`, `13` | none | Somebody is taking the flag |
| `FF 14`, `15` | none | Cannot enter, cannot register |
| `FF 18` | none | Fortress structure error. Not sent |

Other codes meet an assertion.

A click gets the refusal of `B045` as its answer. It opens no window, and the next click on the same object is sent again. The match decides what the click does.

## Rules

- Registration is open for 10 minutes every two hours, from midnight on by the clock of the server machine. Notices follow at 10, 5 and 1 minute.
- Players register alone with Event So-Ok in a town. The conditions are those of the battle arena, with level 20. The same menu entry takes the registration back.
- When the registration ends, the 16 players with the closest levels are split into two teams. The others, or everybody if there are fewer than two, hear that the match is cancelled. There is one match at a time.
- 10 seconds later everybody is in the camp of their team. The fight begins after another 60 seconds and lasts 20 minutes.
- Monsters of the level of the players guard the room of each team. One of them drops the key, the last one at the latest. A click on it opens the door of the own team. Only this team can take it.
- The flag stands in the middle. Taking and planting it take 5 seconds each, and walking away stops them. The carrier has 60 seconds and cannot attack or use skills.
- A planted flag stays on the pole. The other team can take it from there. If the carrier dies or leaves, the flag lies on the ground for 30 seconds and then returns to the middle.
- The dead return to their camp after 30 seconds with full HP and MP. Death costs no items and no EXP. The monsters give neither EXP nor loot.
- The team whose pole has the flag at the end wins. Otherwise it is a draw. If one team is gone, the other one wins at once.
- One minute after the result everybody returns to the place where they stood.

## Rewards and settings

`[game.capture-the-flag]` holds times, sizes and rewards, all with defaults, see `config-templates/agent_server.toml`. The lists are those of the arena. An account gets three rewards a day, counted under the name `capture-the-flag` apart from the arenas. `match-minutes` cannot be more than 20, because the client shows that timer.

## Where the facts come from

- Client texts and packets: level 20, 60 seconds for the carrier, taking the flag back from the other pole, the way home after one minute, the timer of 20 minutes, So-Ok.
- An official announcement of 2008, read as a copy: registration 10 minutes before, every two hours, similar levels, monsters with the key, 5 seconds to plant, 30 seconds until the dead are back, the flag on the own pole at the end wins and anything else is a draw.
- Data: the map is `event.dof`, region `8009`, "Event Donwhang Stone Cave". Its rooms are mirrored: camp, room, door and middle for each team. The camps end in a line that lets people out and nobody in. The places of the doors are the marked areas `structure_pos_event_gate_red_r0` and `_blue_r0` of the rooms. The objects are 24135 to 24144 and the monsters 24344 to 24349, for the levels 25, 45, 60, 75, 85 and 95.

## Local choices

- The places of the poles, the flag and the monsters in these rooms, and that each camp is the outermost room. No file has them. A test walks through the cave on the navigation data of the client: both teams reach the flag and both poles, nobody reaches the camp of the others, and nobody gets past a closed door.
- How long a dropped flag lies, the wait of 60 seconds at the start, and that two players are enough.
- The gift is drawn from a list and arrives in the item chest. The text of the client says "through mail".

## Open decisions for the owner

- **Tickets.** The announcement gave the winner one ticket, and one for each kill within nine levels. Ten tickets bought an item. Which one is unknown. Recommended: none for now.

## Unknown

- Whether the client itself stops at the model of the closed door. The server does, so nobody can take the flag through it.

## Test with the official client

Set `schedule = [{ every-minutes = 5, for-minutes = 2 }]` and `match-minutes = 5`. Use two characters of level 20 or more near So-Ok in Jangan.

1. Talk to So-Ok outside the time and register. The client says that registration is not available.
2. Register both in time. The menu then offers to cancel.
3. When the time is over both reach a camp in the cave. After a minute the match starts with a timer.
4. Click on the closed door: it is locked. Kill the monsters of the own room and click on the key. The door disappears.
5. Click on the flag in the middle, wait for the bar and carry it to the own pole within 60 seconds. Click on the pole.
6. Let the other player take it from there, and kill them on the way. The flag lies on the ground.
7. Let the time run out with the flag on a pole. One sees the victory, the other the defeat. A minute later both stand where they were.
8. Repeat and close one client. The other one wins, and the closed character logs in at its old place.
