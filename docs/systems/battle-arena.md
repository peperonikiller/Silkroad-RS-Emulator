# Battle arena

Switch: `battle-arena` under `[game.systems]`, on by default. While it is off, requests are ignored without a reply and the NPC menu has no entry.

Two teams collect points in one of three arenas, by kills or with a flag. The teams are formed at random, from whole parties, from two guilds, or from hunters and thieves. It has not been tested with the official client yet.

The [survival arena](survival-arena.md) uses the same engine, `silkroad-agent/src/game/arena`. Times, returning, logout and rewards are the same and are described here.

## Messages

"Read" means that the layout was read completely from the client function at the given address. All numbers are little endian. A text is a u16 length and its bytes.

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `74D3` | Request | `1`, u8 type, u8 rule, for a guild also u32 member IDs to the end. Or `2` to cancel | Read | `00E40350`, `00D2E32F` |
| `34D2` | Push | u8 code, then the fields below | Read | `00DF57D0`, `00DEF3F0` |
| `B045` | Reply | With menu bit `1F` two u16 follow the flag byte. The second is the mask of the [Battlefields of Infinity](battlefield-of-infinity.md) | Read | `00DC6520`, `00D1EA80` |

There is no `B4D3`. Every answer is a `34D2`.

First menu word: bits 0 to 3 are the type, `0020` is the score rule, `0040` the flag rule, `8000` shows "cancel". The menu can offer one type at a time. The second word is a bit mask of the Muhan battle entries: `01` to `08` solo and `10` to `80` party, each for the levels 75, 85, 95 and 105. These battles do not exist here, so it is always 0.

Types: 0 random, 1 party, 2 guild, 3 job, 4 ghost, 5 [Styria Clash](styria.md) with request rule 4 and mask `0200`. Rule number 1 in the request is score, 2 is the flag. Both rule bits can be set together, then the window lists both (`00E3FA20`).

Two bytes tell the client who its opponents are. They are the last fields of the team marks in the own spawn `3013` and in the spawn of other players: first the battle arena, then [Capture the Flag](capture-the-flag.md). 0 is red, 1 is blue, `FF` is none, which is also the value of a new character object. While the own byte is not `FF`, the client lets the player attack exactly those with another value (`00A0D860`) and colours the names by it (`009E20B0`). The server sent `FF` for the player and 0 for everybody else before, so the client did not know the teams. Now both have the team from the teleport into the arena until the way home. A party in the survival arena gets it as well.

| `34D2` | Fields | Used for |
| --- | --- | --- |
| `00` | u8 type, u16 rules | Registration is open |
| `03` | u8 type, u16 rules | Registration has ended |
| `04` | u8 type, u8 team | Entered the arena |
| `05` | u8 type | The match is left. Removes the score, the list, the result and the timer (`0086A020`, `006DAC60`). Without it they stay on screen in town. Sent on the way home and to whoever arrives elsewhere early |
| `08` | u32 total, u32 elapsed, in ms | The match starts |
| `09` | u8 type, u8 result (1 win, 2 loss, 3 draw), u8 coins, u32 skill EXP | Result window for types 0–3 |
| `09` | type 5, u8 result, u32 Job EXP, u8 stones, u8 sealed magic runes, u8 sealed reinforcement runes | Styria Clash result |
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
| `FF 09` | none | The conditions are not met |
| `FF 0C` | none | Not in a guild |
| `FF 0D` | none | Job outfit |
| `FF 40` | u32 points | Points gained |
| `FF 41` | u32 blue, u32 red, u8 count, rows of u8 team, text name, u32 score (`00E41930`) | Score and the best five. In a row, 1 is the red dragon and anything else the blue tiger |
| `FF 80` | text name | A player of the own team has the flag, for 60 seconds |
| `FF 81` | none | The other team has the flag |
| `FF 82` | none | A bar of 5 seconds over the own character |
| `FF 83` | none | The flag was dropped |
| `FF 84` | u8 team (0 red, else blue), text name | A flag was placed |
| `FF 85`, `FF 86` | none | Another player is taking, is placing the flag |
| `FF 89` | none | You already have a flag |
| `FF F0` | u32 total, u32 elapsed, u8 type, u8 team | Timer and windows after a loading screen |
| `FF F1` | u8 type | Moving in 10 seconds |

Read, but not sent: `01`, `02`, `06`, `07`, `0A` to `0C`, `0F`, `FF 87` (safe zone), `FF 88` (scores of the flags), and the ghost texts of `FF`.

## Rules

- Open every day from 19:00 to 22:00 by the clock of the server machine. Before and after that the server refuses every registration. While `CONTESTS_OPEN` is false everything stays closed.
- At closing time nothing new starts. A match that has been called or is running is played to its end, with its result, its reward and the way home. A registration only opens if it can end before closing time.
- Registration runs for 10 minutes with notices at 5 minutes and 1 minute. Then the teams are formed. The next registration starts when all matches are over. Random, party, guild and job take turns in the order of `teams`. Job is left out while `jobs` is off.
- Registration needs the NPC `NPC_BATTLE_ARENA_MANAGER` nearby. The player must have level 20, stand in a town, be alive and have finished loading. Not allowed: job outfit, free PvP, riding, transport with goods, trade, stall, a running save of the bag, a return scroll or a logout that has begun.
- Only the leader registers a party, with 4 to 8 members. All members must meet the conditions. Any member can take the registration back, and all hear of it. The registration belongs to the party of that leader. A member who has left it or was dismissed is not taken along and cannot cancel for the others. If the leader leaves the party, the registration ends. The server uses its own member list and ignores IDs in the request.
- Guild: the master registers the members that they choose in the window of the client. The request carries character IDs. The server takes those who are online in the same guild, and always the master. It needs 9 to 16 players, and all must meet the conditions. Whoever leaves the guild is not taken along. One guild forms one side, and the largest guilds meet each other.
- Job: hunters against thieves, everybody alone and in the outfit. One side may have one player more. Who registered last stays out. The texts of the arena show the alias of the job.
- A player has at most one registration, across the arenas and Capture the Flag.
- The conditions are checked again at entry. Whoever does not meet them stays where they are. This also protects a member who has left for a hunt.
- The size decides the map: up to 16 players the small one, up to 32 the middle one, otherwise the large one for 64. More players fill a second map. There is one match at a time on each map. Units go to the smaller team, and to the weaker one if both are equal. Whoever fits nowhere hears "too few players".
- A match without an opponent before it starts is called off.
- After 60 seconds at the start the fight runs for 10 minutes. Both sides are then opponents through `Contests` with `ContestKind::Arena`. `hostile_action_allowed` decides as everywhere. Nobody is an opponent before the start or after the end.
- For a participant only the match decides, from the teleport there until the way home is over. Free PvP, a guild war or a job counts for nothing. This holds for hits, area skills and damage over time. A cape cannot be put on during a match.
- A death during the 10 seconds before the teleport does not count. Whoever is alive again in time takes part as usual.
- A kill of an opponent gives 6 points under the score rule and 1 under the flag rule. Death costs no items and no EXP. The dead return to their start after 10 seconds with full HP and MP.
- Other ways to revive do nothing during a match, and nobody can offer a resurrection to a participant.
- The flag rule: a click on the flag takes it and a click on the pole of the own team plants it. Both take 5 seconds, and walking away stops them. A planted flag gives 1000 points. Then it returns to the middle after 10 seconds. The other team can take it from the pole during that time.
- The carrier has 60 seconds and cannot attack or use skills (`3048`). A buff shows the flag to everybody. If the carrier dies or leaves, the flag lies on the ground for 30 seconds, where anybody can take it. After that, or after the 60 seconds, it is back in the middle.
- Both rules take registrations at the same time and form their own matches.
- The higher score wins. If one team is gone, the other one wins at once.
- 10 seconds after the result everybody returns to the place where they stood, alive and with full HP and MP.

| Event | What happens |
| --- | --- |
| Return scroll or other teleport out | Counts as leaving. A loss, no reward |
| Logout or lost connection | As leaving. The old place is saved, never the arena or an arena death. This also holds on the loading screen home |
| Crash or restart of the server | The match and all registrations are gone. If the last save lies in an arena, the character enters the game at its return point |
| Anybody else in an arena | Goes to their return point. Reverse scrolls and saved places do not lead into an arena, and a death there does not replace the point of the last death. Game masters may stay |

## Rewards

After a finished match one entry is drawn from a list. It uses the reward lists and the daily count of the [events](events.md).

| Result | List |
| --- | --- |
| Win | 10,000 gold (30%), 20 HP potions (25%), 20 MP potions (25%), 2 return scrolls (20%) |
| Draw or loss | 3,000 gold (40%), 10 HP potions (30%), 10 MP potions (30%) |

The potions and scrolls are `ITEM_ETC_HP_POTION_03`, `ITEM_ETC_MP_POTION_03` and `ITEM_ETC_SCROLL_RETURN_02`. Items go to the item chest and gold to the purse. A list can only name gold and stackable items, so no equipment. An account gets five rewards a day, all its characters and both arenas together, counted in `account_event_claims` under the name `arena`. The database counts in the transaction of the reward, so two characters that finish at the same moment cannot get one too many. The [weekend gifts](../npc-quests.md#weekend-gifts-of-event-so-ok) count per account too. The limits of the other events stay per character. Leaving early brings nothing.

With each of these rewards come arena coins, item 27465, to the item chest. The result window shows them.

| Match | Win | Draw or loss |
| --- | ---: | ---: |
| Random, party | 5 | 1 |
| Guild, job | 7 | 2 |

Every finished match of the battle arena also gives EXP and skill EXP, without a daily limit. The client data has a number for each size (`BATTLE_ARENA_REWARD_WIN`, `_DRAW` and `_LOSE` in `gameworldconfigdata.txt`). The server takes it as so many kills of an ordinary monster of the own level.

| Rule | Small | Middle | Large |
| --- | --- | --- | --- |
| Points (win, draw, loss) | 15, 5, 3 | 20, 7, 3 | 25, 8, 4 |
| Flag | 20, 7, 3 | 25, 8, 4 | 30, 10, 5 |

`coins = false` and `experience = false` under `[game.arena]` switch them off.

Record, reward and count are stored in one transaction. If the database is away for a moment, the server tries again up to five times. It does not repeat a commit whose answer was lost, because that could pay twice. If gold was part of it, the player has to sign in again and then sees the stored purse. While another purchase or trade uses the purse, the reward waits for it.

## Settings

`[game.arena]` holds times, sizes and rewards. `teams` lists who can register in turn. The section and each line are optional. The defaults stand in `config-templates/agent_server.toml`. `schedule` takes the same windows as the events, also for single days or across midnight. An empty list keeps the arenas closed. A wrong time, item code, amount or chance stops the start of the agent.

`configs/cluster/region_bind_assoc.toml` decides which regions are loaded. `SURVIVAL_DESERT` and `SURVIVAL_PALACE` were off and are on now. A map that is not loaded stays closed, and the log names it at the start.

The server needs the migrations `20261229000017_event_claims` and `20261229000028_owner_rules`.

## Facts of the client data

The start places are the `GATE_ARENA_SCORE_*` and `GATE_ARENA_FLAG_*` rows of the teleport data (188 to 193 in the worlds 45 to 47). 1000 points for a flag, 1 for a kill, 60 seconds for the carrier and 9 to 16 members of a guild come from texts, the 5 seconds from the bar of the client. 6 points for a kill, the party minimum of 4 and the level of the flag event come from texts and item data.

The coin amounts are not in the client. Players of the official game named them in [2010](http://www.silkroadforums.com/viewtopic.php?f=2&t=123871), and [SRO Codex](../../Notes/SROCODEX-MECHANICS.md#battle-arena) has the same. It also reads the numbers of the world data as kills. An older version of this page took those for coins.

## Local choices

- Length of registration and match, level 20 and the reward lists.
- A match needs one player on each side, so two testers are enough.
- Coins come with the five rewards of the day and not with every match. No official daily limit was found.
- Revival after 10 seconds, results for 10 seconds.
- The places of the poles and of the flag. The data has the starts only. The flag stands in the middle between both, and each pole outside the camp of its team, because nobody can climb back into a camp. A test walks there on the navigation data of the client, from both sides and back.
- How long a dropped or planted flag stays, and that the master of a guild always plays.
- Hunters are red.
- The number of the teams. The client shows red for 0.

## Open decisions for the owner

- **Arranged matches.** Two groups that know each other can end matches quickly and collect the rewards of the day. The owner chose a daily limit per account. Several accounts can still do this. A minimum number of players or points would be a further answer. Recommended: keep the rewards small and watch it first.

## Not built

- Monsters in the arena (1, 3, 8 and 60 points). Their places are not in the data.
- Ghost.
- A ranking of the battle arena. No window of the client asks for one. Only the [survival arena](survival-arena.md) has rankings.
- The coin shop, menu entry `58`.
- Copies of a map for several matches.

## Unknown

- Whether the official server gave coins for every match.

## Test with the official client

Set `schedule` and `registration-minutes = 1`, and use two characters of level 20 in Jangan.

1. Talk to the battle arena manager before the opening time and register. "Registration is currently closed" must appear.
2. At the opening time both see the notice. Register both. Talk to the NPC again: the menu shows the cancel entry. Cancel and register again.
3. After the notice of the end both see "moving" and reach the small arena ten seconds later.
4. Before the start neither can attack. After one minute the timer runs and both can.
5. Kill the other player. The killer sees 6 points. The points stand beside the emblem of the own team.
6. The dead player returns after 10 seconds, alive. The timer goes on where it was.
7. When the time is over both see the result, then stand at their old place.
8. A reward has arrived, gold in the purse or an item in the item chest.
9. Repeat, and close one client during the match. The other one wins. The closed character logs in at its old place.
10. Repeat, and use a return scroll. The player reaches the town and stays there.
11. Set `teams = ["random"]` and register both with the flag rule. Click on the flag in the middle, wait for the bar, walk to the own pole and click on it. Both see the text, and the score shows 1000 points.
12. Repeat and let the other player kill the carrier. The flag lies on the ground, and the other player can take it.
13. Try to attack as the carrier. The client says that a flag carrier cannot.
14. Set `teams = ["guild"]` and `guild-size = 1`. Let the masters of two guilds register. Then `teams = ["job"]` with a hunter and a thief in their outfits.
