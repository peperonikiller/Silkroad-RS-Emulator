# Dungeon copies and party calls

Switch: `dungeon-calls` under `[game.systems]`, on by default. It covers `7519`, `751A`, `751C` and `751D`. Two dungeons have calls: the [Forgotten World](forgotten-world.md), and the [Battlefield of Infinity](battlefield-of-infinity.md), which is closed until the owner fills in its fights. The [Pharaoh's Tomb](pharaoh-tomb.md) and the [Dungeon of Vicious Shadows](vicious-shadows.md) use the same copies, but their data has no manager who could call.

## Messages

| ID | Direction | Layout | Evidence | Address |
| --- | --- | --- | --- | --- |
| `7519` | client | u32 NPC | read | `00D48EF0`, menu entry 3D |
| `B519` | server | 1, u8 count, rows of u32 member, u8 state, u8 level, u16 minutes left; or 2, u16 code (texts 0D) | read. State must be 1 to 3, or the client aborts. Only 2 enables the button. The window shows the third number under "Level", seen in the official client | `00E0B0D0` |
| `751A` | client | u32 member | read | `00D48FA0` |
| `B51A` | server | 1; or 2, u16 code (texts 21) | read | `00E054B0` |
| `751A` | server, unasked | u32 call, u32, u32, text leader | read. The first number comes back in the answer. No use of the next two was found, the server sends the leader and 0 | `00E05510` |
| `751C` | client | u32 call, u32, u8 1 yes or 0 no | read. The second number is probably the own ID, the server ignores it | `00D3C2F0`, `00F59130` |
| `B51C` | server | 1; or 2, u16 code (texts 0D) | read | `00DF8620` |
| `751D` | client | u32 NPC | read | `00D491B0`, menu entry 3E |
| `B51D` | server | 1; or 2, u16 code (texts 01) | read | `00E0DE00` |
| `300C` | server, unasked | u16 `0C1A`, u8 minutes | read. "After %d minute, instance dungeon will vanish." | `00D9E880` |

The menu bits in `B045` are 26 for entry 3D and 28 for entry 3E (`00D16A90`). Only the manager inside a copy has them. `300C` with `0C1B` announces the depth of the [Pharaoh's Tomb](pharaoh-tomb.md). The client aborts for the worlds of the Battlefield of Infinity, so the server never sends it there. The codes come from `00CD6ED0` and `00CDE110`.

## How a copy works

The number of the copy is part of `Position`. 0 is the open world. Two positions with different numbers are infinitely far apart, so sight, chat, attacks, area damage, heals, resurrection, loot, shared experience, trades and NPC use end at the border of a copy. What appears next to somebody takes the copy from them: drops, pets, escorts and ordered monsters.

Each player in a copy keeps the place where they entered. Every save stores that place and never the place inside. A logout, a crash or a restart of the server therefore puts them back in the town. A teleport replaces the whole position, so every scroll or gate leaves the copy. Reverse Return never leads into a copy and does not work in one.

## Rules

- Only the party leader inside a party copy can open the window and call. The member must be in the own party.
- The member gets a question. Only that member can answer it, once, within 25 seconds. The box of the client closes after 20 seconds.
- The rules for entering are checked at the call, at the answer, and again when the entry is counted.
- A member must be alive, in a town, of the right level, without job outfit, cape, ride, transport, stall, trade or a running teleport.
- 5 seconds between two calls, as the text of the client says.
- Whoever leaves the party or is kicked is sent home while the party still exists. If the party is gone, the players inside may finish. A party of two ends with a kick, so there the kicked member stays inside. In a party of three they are sent home.
- The copy ends with its time, or 5 minutes after the last player left. Then all monsters, drops and NPCs in it are removed.
- Warnings come 30, 20, 10 and 5 minutes before the end, as the game data says.
- Players do not fight each other in a copy, whatever their capes and contests are. They cannot trade, ride or summon a transport there.
- A dead player uses the normal revival. When the copy ends they arrive in the town still dead.

## Local choices

- 25 seconds for an answer, 5 minutes for an empty copy.
- A player who walks off the map of the copy is put back to its entrance.
- An entry is counted before the teleport. It is given back when the player can no longer enter. A crash of the server in that moment costs the entry.
- A refusal without a fitting text uses the text for "busy".

## Unknown

- What the two extra numbers in the question are for.
- Whether an official server tells the leader that a member refused. The server says nothing.

## Test with the official client

Fill in a fight for `party-75` first, see [Battlefield of Infinity](battlefield-of-infinity.md).

1. Form a party of three at level 71 to 80 with shared experience and items. The leader enters.
2. The leader talks to the manager inside. "Summon Party member" and "Exit Dungeon" are in the menu.
3. Open the summon window. Both members are listed with their level and the rest of the time.
4. Call one member. The question names the leader. Refuse. Nothing happens. Wait 5 seconds, call again, accept. The member arrives inside.
5. Put on a cape with the third member and call. The leader reads why it fails.
6. Exit with the member. They stand where they accepted. Enter again. It is refused.
7. Log out inside and log in again. The character is in the town.
8. Let a second party enter. The two parties do not see each other, their monsters, drops or chat.
