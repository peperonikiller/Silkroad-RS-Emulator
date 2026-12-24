# Dungeon of Vicious Shadows

Switch: `vicious-shadows` under `[game.systems]`. It exists and has no effect. The messages are known and tested in `silkroad-protocol`. The server does not handle them, and no NPC offers the dungeon.

## Messages

| ID | Direction | Layout | Evidence | Address |
| --- | --- | --- | --- | --- |
| `766A` | client | u8 1 start; u8 2, u32 reference ID of the stone, release; u8 3 leave | read | `00D2F365`, `00D2F403`, `00866E6D` |
| `B66A` | server | u8 kind, u8 1; or u8 kind, other u8, u16 code | read | `00E05DE0` |
| `366A` | server, unasked | u8 kind, then the fields below | read | `00E05E70` |

| Kind of `366A` | Fields |
| --- | --- |
| 11 | u32 seconds, u8 running, u8 most releases, u8 released |
| 12, 16 | u32 minutes |
| 15 | u32 seconds |
| 13, 17, 21, 22 | none |
| 14 | text, u32. The meaning of both is not settled, so the protocol crate leaves this kind out |

Codes of `B66A` (`0102BA80`): D406 only inside, D407 world not found, D408 monster not found, D409 requirements not met, D40A not playing, D40B no more releases. Menu bits: 3B start, 3C release, 3D return to town.

## What the game data says

Entrance by NPC 42398, gate 340 to 341, region 801A, level 70 and more. A party of up to 8, 100 copies, 30 minutes of play, start by itself after 140 minutes. 5 releases at the stones 42400 to 42404 for the bosses 42388 to 42392. Ticket 42254, 42255 or 42422 is spent on entering. Nobody can leave or disband the party inside.

## Why it is not built

- **No floor.** Region 801A is a dungeon region. The server loads no floor and walls for those. Monsters could neither walk nor attack, and the server could not check where a player walks.
- **Movement in dungeon regions.** The client probably sends and reads wider coordinates there. That form of `7021` and `B021` was not read, and the server knows only the form of the open world.
- **The spot of a released boss** is not in the data that was read.

The copies of a map from [dungeon calls](dungeon-calls.md) can carry this dungeon once the first two exist. The ordinary travel list refuses gates 340 and 341.

## Test with the official client

Nothing can be tested. NPC 42398 must look the same with the switch on or off.
