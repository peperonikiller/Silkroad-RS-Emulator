# Capture the flag

Not built. The switch `capture-the-flag` has no effect and can be removed. The request `74B2` is ignored, the flag byte in `B045` stays 0 and no NPC menu shows the entry.

Fights between the two teams are allowed by the owner. What is missing is the place: the client data has no positions for the start of each team, the flag, the poles, the doors, the keys or the monsters. The names of these objects exist, their places do not. Without a flag to carry and a pole to reach there is no game. The flag rule of the [battle arena](battle-arena.md) is closed for the same reason.

## Messages

Read from the client. None is sent.

| ID | Direction | Layout | Client address |
| --- | --- | --- | --- |
| `74B2` | Request | empty. The client asks for level 20 first. NPC menu entry 38 | `00D2E18E` |
| `B045` | Reply | The byte after the menu mask: 1 shows "register", 2 shows "cancel" | `00D20A70` |
| `34B1` | Push | u8 code, see below. There is no `B4B2` | `00D9BB10`, `007695D0` |

| `34B1` | Fields | Meaning |
| --- | --- | --- |
| `02`, `0D`, `0E` | none | 10 minutes, 5 minutes, 1 minute until the start |
| `03` | none | Nothing visible |
| `04` | none | Started |
| `05` | none | Hides the timer |
| `08` | u16 | If it equals a stored value, shows the mission and a timer of 20 minutes |
| `09` | none | Ended |
| `0A` | u32 object | Marks the carrier |
| `FF 00` | none | Registration changed |
| `FF 04`, `05`, `06` | none | Not available, level, cancelled |
| `FF 08` | none | The door is locked |
| `FF 09` | text | Somebody took the flag and has 60 seconds |
| `FF 0A` | none | The other team has the flag |
| `FF 0B` | u32, u8 team, text | Key taken |
| `FF 0C` | none | Window for return or revival |
| `FF 0E` | u32 ms | Elapsed time |
| `FF 0F` | none | The flag was dropped |
| `FF 10` | u8 team, text | The flag was planted |
| `FF 11`, `16`, `17` | none | Won, lost, draw |
| `FF 12`, `13` | none | Somebody is taking the flag |
| `FF 14`, `15` | none | Cannot enter, cannot register |
| `FF 18` | none | Fortress structure error |

Other codes meet an assertion.

## What an owner has to supply

Positions for two starts, the flag, the poles and the doors, best measured in the arena with a game master character. Registration, teams, teleports, score and return already exist in `silkroad-agent/src/game/arena` and can be used for it. Recommended: leave it closed until the battle arena has passed its test.
