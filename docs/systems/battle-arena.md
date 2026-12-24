# Battle arena

Switch: `battle-arena` under `[game.systems]`, on by default. While it is off, requests are ignored without a reply and the NPC menu has no entry.

Two teams collect points in one of three arenas. The teams are formed at random or from whole parties. It has not been tested with the official client yet.

The [survival arena](survival-arena.md) uses the same engine, `silkroad-agent/src/game/arena`. Times, returning, logout and rewards are the same and are described here.

## Messages

"Read" means that the layout was read completely from the client function at the given address. All numbers are little endian. A text is a u16 length and its bytes.

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `74D3` | Request | `1`, u8 type, u8 rule, for a guild also u32 member IDs to the end. Or `2` to cancel | Read | `00E40350`, `00D2E32F` |
| `34D2` | Push | u8 code, then the fields below | Read | `00DF57D0`, `00DEF3F0` |
| `B045` | Reply | With menu bit `1F` two u16 follow the flag byte | Read, second word unknown | `00DC6520`, `00D1EA80` |

There is no `B4D3`. Every answer is a `34D2`.

First menu word: bits 0 to 3 are the type, `0020` is the score rule, `0040` the flag rule, `8000` shows "cancel". The menu can offer one type at a time. The second word is always sent as 0.

Types: 0 random, 1 party, 2 guild, 3 job, 4 ghost, 5 job war. Rule number 1 in the request is score.

| `34D2` | Fields | Used for |
| --- | --- | --- |
| `00` | u8 type, u16 rules | Registration is open |
| `03` | u8 type, u16 rules | Registration has ended |
| `04` | u8 type, u8 team | Entered the arena |
| `08` | u32 total, u32 elapsed, in ms | The match starts |
| `09` | u8 type, u8 result (1 win, 2 loss, 3 draw), u8 coins, u32 skill EXP | Result window |
| `0D`, `0E` | u8 type, u16 rules | 5 minutes, 1 minute left |
| `FF 00` | u8 action (1 registered, 2 cancelled), u8 type | Registration |
| `FF 02` | u8 type | Already registered |
| `FF 03` | none | Not registered |
| `FF 04` | none | Closed |
| `FF 05` | none | Level too low |
| `FF 06` | u8 type | Too few players |
| `FF 08` | u8 type | Could not enter |
| `FF 0A` | none | Not possible in this situation |
| `FF 0B` | none | No party, or not its leader |
| `FF 0D` | none | Job outfit |
| `FF 40` | u32 points | Points gained |
| `FF 41` | u32, u32, u8 count, rows of u8 team, text name, u32 score | Score and the best five. In a row, 1 is the red dragon and anything else the blue tiger |
| `FF F0` | u32 total, u32 elapsed, u8 type, u8 team | Timer and windows after a loading screen |
| `FF F1` | u8 type | Moving in 10 seconds |

Read, but not sent: `01`, `02`, `05` to `07`, `0A` to `0C`, `0F`, and the guild, job, flag and ghost texts of `FF`.

## Rules

- Open every day from 19:00 to 22:00 by the clock of the server machine. While `CONTESTS_OPEN` is false everything stays closed.
- Registration runs for 10 minutes with notices at 5 minutes and 1 minute. Then the teams are formed. The next registration starts when all matches are over. Random and party take turns. Nothing starts after closing time, but a match that has been called is played to its end.
- Registration needs the NPC `NPC_BATTLE_ARENA_MANAGER` nearby. The player must have level 20, stand in a town, be alive and have finished loading. Not allowed: job outfit, free PvP, riding, transport with goods, trade, stall, a running save of the bag, a return scroll or a logout that has begun.
- Only the leader registers a party, with 4 to 8 members. All members must meet the conditions. Any member can take the registration back, and all hear of it. The server uses its own member list and ignores IDs in the request.
- A player has at most one registration, across both arenas.
- The conditions are checked again at entry. Whoever does not meet them stays where they are. This also protects a member who has left for a hunt.
- The size decides the map: up to 16 players the small one, up to 32 the middle one, otherwise the large one for 64. More players fill a second map. There is one match at a time on each map. Units go to the smaller team, and to the weaker one if both are equal. Whoever fits nowhere hears "too few players".
- A match without an opponent before it starts is called off.
- After 60 seconds at the start the fight runs for 10 minutes. Both sides are then opponents through `Contests` with `ContestKind::Arena`. `hostile_action_allowed` decides as everywhere. Nobody is an opponent before the start or after the end.
- A kill of an opponent gives 6 points. Death costs no items and no EXP. The dead return to their start after 10 seconds with full HP and MP.
- Other ways to revive do nothing during a match, and nobody can offer a resurrection to a participant.
- The higher score wins. If one team is gone, the other one wins at once.
- 10 seconds after the result everybody returns to the place where they stood, alive and with full HP and MP.

| Event | What happens |
| --- | --- |
| Return scroll or other teleport out | Counts as leaving. A loss, no reward |
| Logout or lost connection | As leaving. The old place is saved, never the arena |
| Crash or restart of the server | The match and all registrations are gone. If the last save lies in an arena, the character enters the game at its return point |
| Anybody else in an arena | Goes to their return point. Reverse scrolls and saved places do not lead into an arena. Game masters may stay |

## Rewards

A finished match brings items to the item chest: 20 HP and 20 MP potions (`_03`) and 2 return scrolls (`_02`) for a win, 10 and 10 potions for a loss or a draw. A character gets this five times a day, both arenas together. Leaving early brings nothing. Items and the daily count are stored in one transaction, which is never repeated. If the database fails, the reward is lost and the log says so.

## Settings

`[game.arena]` holds times, sizes and rewards. The section and each line are optional. The defaults stand in `config-templates/agent_server.toml`. An unreadable time keeps the arenas closed. An unknown reward item is skipped with a warning.

`ArenaConfig::open_until` is the only place that knows the opening times, so another time table can replace it.

`configs/cluster/region_bind_assoc.toml` decides which regions are loaded. `SURVIVAL_DESERT` and `SURVIVAL_PALACE` were off and are on now. A map that is not loaded stays closed, and the log names it at the start.

The server needs the migration `20261229000020_arena_rewards`.

## Facts of the client data

The start places are the `GATE_ARENA_SCORE_*` rows of the teleport data. 6 points for a kill, the party minimum of 4, the level of the flag event and the arena coin amounts come from texts and item data. Coins would be 15, 3 and 5 for win, loss and draw in the small arena, 20, 3, 7 and 25, 4, 8 in the others.

## Local choices

- Length of registration and match, level 20 and the item list.
- A match needs one player on each side, so two testers are enough.
- Coins and skill EXP are shown as 0, and none are given.
- Revival after 10 seconds, results for 10 seconds.
- The number of the teams. The client shows red for 0.

## Open decisions for the owner

- **Arena coins.** They buy equipment from the coin merchant, so they are not small rewards. Recommended: none for now.
- **Gold.** The default list has no gold, because the item chest cannot hold any. Recommended: leave it so.

## Not built

- Monsters in the arena (1, 3, 8 and 60 points). Their places are not in the data.
- The flag rule. See [capture the flag](capture-the-flag.md).
- Guild, job, ghost and job war teams.
- The coin shop, menu entry `58`.
- Copies of a map for several matches.

## Unknown

- The second menu word of `B045`.
- Which side the first number of `FF 41` belongs to. The server sends red first.

## Test with the official client

Set `from`, `to` and `registration-minutes = 1`, and use two characters of level 20 in Jangan.

1. Talk to the battle arena manager before the opening time and register. "Registration is currently closed" must appear.
2. At the opening time both see the notice. Register both. Talk to the NPC again: the menu shows the cancel entry. Cancel and register again.
3. After the notice of the end both see "moving" and reach the small arena ten seconds later.
4. Before the start neither can attack. After one minute the timer runs and both can.
5. Kill the other player. The killer sees 6 points. **Check that the points stand on the right side of the score window.**
6. The dead player returns after 10 seconds, alive. The timer goes on where it was.
7. When the time is over both see the result, then stand at their old place.
8. Open the item chest. The rewards are there.
9. Repeat, and close one client during the match. The other one wins. The closed character logs in at its old place.
10. Repeat, and use a return scroll. The player reaches the town and stays there.
