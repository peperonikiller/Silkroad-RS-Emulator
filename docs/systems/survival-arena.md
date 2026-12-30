# Survival arena

Switch: `survival-arena` under `[game.systems]`, on by default. While it is off, requests are ignored without a reply and the NPC menu has no entry.

Parties or single players fight without revival. It has not been tested with the official client yet. Opening hours, conditions, returning, logout, settings and rewards are those of the [battle arena](battle-arena.md).

## Messages

"Read" means that the layout was read completely from the client function at the given address. All numbers are little endian. A text is a u16 length and its bytes. Kind is 0 for party and 1 for solo. Matching is 0 to 2.

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `7604` | Request | u8 action (1 join, 2 cancel), u8 kind, u8 matching | Read | `00D2F24F`, `00E2C4A9` |
| `B604` | Reply | u8 action, then: 1 or 2 with u8 `1`, u8 kind, u8 matching (join adds u8 running, u8 waiting players), or u8 `2`, u16 error. Action 3: u8 kind, u8 matching, u16 `C410` | Read | `00E0D170` |
| `3604` | Push | u8 code, then the fields below | Read | `00E0B4C0` |
| `7605` | Request | `1`, u8 kind. Or `2`, u16 season, u8 kind | Read | `00E318A0` |
| `B605` | Reply | `1`, u8 kind. `2`, u16 season, u8 kind. `3`, u8 kind. Then u8 `1` with rows or u8 `2`, u16 error | Read | `00E0DA60`, `00E309B0`, `00E307D0` |
| `B045` | Reply | For `NPC_SURVIVAL_ARENA_MANAGER` a block follows: u8 count, then u8 kind, u8 open, if open u8 state, u8 has end, u32 end in seconds of the day, then u16 first and u16 last past season | Read | `00DC6520` |

State 0 shows the entry to join and anything else the entry to cancel (`00D1C930`). The server sends 1 only to a player who is registered in or plays a survival match.

The client learns its kind only from a successful join reply (`006D7490`) and reads `0E` and `12` by it. So every member of a party gets that reply, not only the leader. `0B` and `0C` name their own kind. The client keeps the value over a teleport, and a lost connection takes the player out of every match.

The last byte of the join reply is the number of players who wait for the same match, the new ones included. The icon shows it for solo (`00CD5860`). Nothing raises it later, so an early player keeps seeing the old number.

The client reads the block in `B045` for this NPC in any case. The server therefore also sends it while the system is off. Before, the rest of that reply was read wrongly.

| `3604` | Fields | Used for |
| --- | --- | --- |
| `04`, `05` | u8 kind | Opened, closed |
| `0B` | u8 kind, for a party u8 team, u32 seconds | The round starts |
| `0C` | u8 kind, u8 result (0 win, 1 draw, 2 loss), for a party u8, u8 rounds of red and blue, coins, for solo then u8 place, then three u16 wins, draws, losses | Result window |
| `0E` | u32 unique ID, text name, for the fallen player of a solo match u8 place | A player has fallen |
| `12` | Party: u8 round, then twice u8 team, u8 rounds won, u8 survivors. Solo: u8 survivors | Standing |
| `13` | u8 team, `FF` for nobody | Winner of the round |
| `14` | u8 team | In the safe place, starts 60 seconds |
| `15` | u8 unknown, u32 ms | Sets the timer |
| `17` | none | Clears the state |
| `18` | u8 seconds | Moving soon |

Read, but not sent: `11` (registered by the party leader), `03` and `19` (opens in), `09`, `0A`, `0F` and `16`.

`3607` (u8 kind) shows "Survival Arena is in progress. To participate, speak with the Arena Manager in town." It changes nothing else in the client. The server sends it once to a player who signs in while the arena is open and has the level for it. The text is read, the moment is a local choice.

Errors are texts of category `28`: `C403` level, `C404` situation, `C405` not open, `C407` not the leader, `C408` no result, `C40B` dead, `C40C` job outfit, `C40E` riding, `C40F` trading, `C410` called off, `C417` no party, `C419` party size.

## Matchings

| Matching | Map | Party | Solo |
| --- | --- | --- | --- |
| 0 | Colosseum | 4 against 4 | Up to 8 players, the last one wins |
| 1 | Desert | 8 against 8 | Up to 16, the last two win |
| 2 | Palace | 16 against 16 | Up to 32, the last four win |

The sizes and the number of winners are texts of the client. The places come from its safety zones.

## Rules

- The NPC menu can offer one kind at a time. Party and solo take turns by the hour, counted back from the end: party from 19:00, solo from 20:00, party from 21:00. A registration that has found no match by then, or by closing time, is called off with a message. A match that has been called is played to its end.
- Only the leader registers a party. It must not be larger than one side. Several parties can form a side.
- A match starts as soon as it is full. After two minutes it also starts with fewer players: party sides may differ by one, and solo needs twice as many players as can win.
- One match at a time on each map. Party and solo share the maps.
- 60 seconds in the safe place, then the fight.
- Party: best of five rounds of at most 5 minutes. A round ends when one side has nobody left. When the time runs out, the side with more survivors wins it. Equal numbers give the round to nobody. All return to their start between rounds, alive.
- Solo: one round. It ends when only the winners are left. If the time runs out first, the survivors draw.
- Nobody comes back during a round. A return scroll does not work for the dead, so they wait until the end and see the fight.
- In a party match the spawn carries the team, see [battle arena](battle-arena.md#messages). In a solo match it does not, and it is not verified that the client lets everybody attack each other there without the attack key.
- Party members who meet in a solo match are opponents. Area effects still spare them.
- Leaving is a loss and is counted.
- Every game counts in the ranking of its kind. The order is wins, then draws, then fewer losses. The window gets the best 50 characters of the realm and the own place.

The server needs the migrations `20261229000017_event_claims`, `20261229000021_survival_records` and `20261229000028_owner_rules`.

## Coins

`refsurvivalpvprewards.txt` has the coins of a match, the same for all sizes. They come to the item chest with each of the [daily rewards](battle-arena.md#rewards), and the result window shows them.

| Match | Item | Win | Draw | Loss |
| --- | --- | ---: | ---: | ---: |
| Party | 41309 | 10 | 5 | 3 |
| Solo | 41310 | 10 | 3 | 3 |

The table has no draw for a solo match. The server counts it like a loss.

"Purchase of Survival Arena rewards articles" at the manager opens the shop of the four crests, each a title for a time. Two are bought with party coins (280 for 41315, 340 for 41339) and two with solo coins (280 for 41340, 340 for 41341).

## Local choices

- Coins come five times a day at most, counted for the whole account together with the battle arena. A [preview of March 2013](http://www.silkroadforums.com/viewtopic.php?f=1&t=133752) allows ten, without a period.
- No entry fee. The dialogue of the client names 10,000 gold. The preview ties it to a late registration at the manager, and here that is the only way in.
- The five rounds of a party match, won by the first side with three, come from the preview. It also has the levels 116 to 120 only. This server opens the arena from level 20.

- The length of a solo match, the waiting time and the smallest number of players.
- The kinds change every hour.
- One season without an end. Asking for an older one answers "no result".

## Open decisions for the owner

- **Seasons and prizes.** The window counts 40 games of a season. Recommended: none until the arena is in use.

## Unknown

- Action 4 of `7604`, from menu entry `61`. It is ignored.
- The first byte of `15`.
- `B605` kind 4, past own results, is known in layout and not used.

## Test with the official client

Set `from`, `to` and `fill-seconds = 30`, and use characters of level 20 near the manager in Jangan.

1. In a solo hour talk to the manager. The menu names solo and the closing time and offers to join. Afterwards it offers to cancel. Register two characters for the last man standing.
2. After the waiting time both reach the colosseum. A timer of 60 seconds runs and neither can attack.
3. After the start kill one. The other wins. The fallen player sees second place.
4. Both return to their old places. The ranking window shows one game for each.
5. In a party hour let two parties register, each by its leader. A member who is no leader gets a refusal. Let one member play a solo match first, and check that names and survivors are shown correctly in the party match.
6. Play three rounds. The standing shows the rounds, and the dead are alive again in the second one.
7. Open the ranking of an older season. The client says that there is no result.
8. Repeat step 2 and close one client. It logs in at its old place, and the game counts as a loss.
