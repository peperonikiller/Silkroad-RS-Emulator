# Egypt temple

The contest between the job unions: merchants and hunters are one union, thieves the other. Quests in the temple earn points, and the union with more of them may enter the shrines of its gods.

On by default. `egypt-temple = false` under `[game.systems]` closes the shrines and their quests. It also needs `jobs`. The migration `20261231200000_egypt_temple.sql` is required either way. No part of this passed a test with the official client yet.

An earlier version of this page said that no gate leads to the shrines and that nothing earns points. Both were wrong: `gameworldconfigdata.txt` has the ways in, and `refquestreward.txt` has the points.

## The temple

Merchants and hunters enter through gate 173, thieves through 174. The gates ask for level 105 and the outfit of the own job, as before. New are the other conditions of `GROUP_TEMPLE_DEFAULT`:

| Condition in the data | Answer in `B05A` |
| --- | --- |
| No free PvP cape | `1C0B`, busy. The client has no text of its own for it |
| From 30 players on, no union has more than 70 of 100 | `1C2D` |
| 15 seconds untouchable after entering | No answer. The protection ends early with the first skill |

The gate window now shows how many of each union are inside. The client shows these numbers from 30 on.

## The shrines

| Shrine | Region | Places | Who enters | God | Ordinary monsters |
| --- | --- | ---: | --- | --- | --- |
| Selkis | 800A | 500 | Everybody in an outfit | 32767 | Yes |
| Neith | 800B | 500 | Everybody in an outfit | 32768 | Yes |
| Anubis | 800C | 500 | By points, group 0 | 32769 | Yes |
| Isis | 800D | 500 | By points, group 0 | 32770 | Yes |
| Haroeris | 800E | 500 | By points, group 1 | 26681, placed by the server | Yes |
| Seth | 800F | 32 | By points, group 1 | 26683, **moved**, see below | Yes |

Places, targets and limits are the rows `ENTER_GATE`, `ENTER`, `LEAVE_GATE` and `LEAVE` of `gameworldconfigdata.txt` and the numbers of `gameworlddata.txt`. The way to Seth is inside the shrine of Haroeris. The way out of both leads to the temple.

- Portals 27002 and 27001 (Seth) stand at these places. They are always visible. A closed one refuses.
- Refusals: `0004` too far, `1C0B` busy, `1C10` with a transport or goods, `1C30` riding, `1C2E` no outfit, `1C2C` below level 105, `1C2F` no right or closed, `1C25` full.
- The way out is always open, also without the outfit.
- The gods, except Seth, stand where the packed spawn data has them and return after three hours, as the data says. They first appear three hours after the server starts.
- There is one copy of each shrine. The data allows five. Local choice.

### Who has to leave

The server looks at everybody in the temple and its shrines all the time.

| Case | Where to |
| --- | --- |
| The period ends, or the outfit is taken off inside | Return point |
| Login in a shrine without the right to be there | `FAILED_ENTER_WORLD` of the data: region 22347 for hunters, 21067 for thieves. Without an outfit the return point |
| In the temple itself without an outfit | Return point |

The dead rise on the way. Game masters may stay. After a restart nobody is moved until the periods were read from the database.

## Points and periods

A turn-in stores the points in the same transaction as the reward, so each turn-in counts exactly once. The client shows "[%d]of AP points gained." (`304E` kind 10).

| Quests, hunters / thieves | Points | For |
| --- | ---: | --- |
| 613, 614, 615 / 619, 620, 621 | 100 | Anubis and Isis |
| 616 / 622 | 200 | Anubis and Isis |
| 617 / 623 | 500 | Anubis and Isis |
| 631, 632 / 637, 638 | 200 | Haroeris and Seth |
| 633 / 639 | 1000 | Haroeris and Seth |
| 634 / 640 | 100 | Haroeris and Seth |
| 635 / 641 | 300 | Haroeris and Seth |

`[game.egypt-temple]` has the periods. When one begins, the server compares the points of its group, stores the decision and sets the points to zero, all in one transaction. Points of a later turn-in count for the next period. The ways in open 30 minutes later and stay open until the period ends.

- The union with more points enters. After a tie everybody enters Anubis and Isis, and nobody Haroeris and Seth.
- The decision belongs to the time at which the period began. A restart, a clock that is set back and the repeated hour in autumn do not compare the points a second time. If the clock is set back by less than a day into an earlier period, that period stays closed.
- If the server was off when a period began, it decides as soon as it is back within that period.

## Messages

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `74DF` | Request | u8 0 and u32 NPC, or u8 1 for the icon | Read | `00D47CD0`, `00D2E7C5`, `00A80E70` |
| `B4DF` | Reply | u8 0 and two groups: u8 union, month, day, hour, minute of the end of the count, the same of the next opening, u32 hunters, u32 thieves. Or u8 1 and u8, where 1 shows text `1C26` | Read. That the first number belongs to the hunters is inferred from the order of the icons | `00E05240`, `0088EF30` |
| `74E0` | Request | empty | Read | `00D47C30` |
| `B4E0` | Reply | Two groups of u32 hunters, u32 thieves | Read | `00E051B0` |
| `34E1` | Push | u8 1 shows and 0 hides the point icon. The server had this as an attendance icon. It is icon A5, `CIFConfirmReputationGuide`, and a click sends `74DF` | Read | `00E05450`, `0088EF90`, `006D6085`, `00A80E70` |
| `300C` `0C17` | Push | u8 group, u8 minutes: "[%s] entering has only %d minutes left." | Read | `00DA1797` |
| `300C` `0C18` | Push | u8 group, u8 union, and for groups 0 and 1 the two times: "%s is able to enter [%s]." | Read | `00DA0E7C` |
| `300C` `0C1A` | Push | u8 minutes: "After %d minute, instance dungeon will vanish." | Read | `00D9E880` |
| `304E` `10` | Push | u32: "[%d]of AP points gained." | Read | `00DDB3B2` |
| `B045` | Reply | Menu bit `1A` with rows, and for 27001 two u8 before the menu: players inside and most | Read | `00D1BC30`, `00D1BF3A`, `00DC6C9C` |
| `705A` | Request | u32 portal, u8 3, u8 0 | Read | `00D2DFBD` |

Groups: 0 Anubis and Isis, 1 Haroeris and Seth, 2 Selkis and Neith. Unions: 0 nobody, 1 hunters, 2 thieves, 3 everybody. `0C19` changes the window without a text (`00DA1694`). The server does not send it.

Menu bit `3C` opens the window. Kapado (26770) shows it to hunters, Mohaira (26769) to thieves and Mansuana (26773) to both. Anybody else gets text `1C26`. The client data does not name these agents for it. They give the quests of the contest.

## Quests

`tools/egypt_quests.py` generates 27 quests: 552 to 558 and the 20 quests with points. All are open.

- **Gods, 552 to 558.** The quest gives a crystal and asks for the heart of the god. 556 hunts Haroeris, and 557 and 558 follow it.
- **"Executing 20 Thieves at Level 105 and Higher", 617, and 623 against hunters.** Both players wear the outfits of opposite unions and are in the temple or a shrine. The loser has level 105 or more. The normal rules for job fights decide who can attack whom, see [Jobs](jobs.md#robbery).
- **Marks of Strength, 635 and 641.** The client has no chance for them. Every monster on the list gives one each time, like in the other generated quests.

## Local choices

- **The place of Seth.** The packed spawn data puts Seth at 0.35, -160.69, 238.62. Two lines of walls in the client's floor data separate that place from the hall. Nobody could come nearer than 11.5 meters, and an attack does not pass a wall. The server puts Seth 12 meters further forward, at 0.35, -144, 118.62, where players can walk. The row is in `silkroad-agent/data/world-uniques-1696.tsv`.
- **The place of Haroeris.** Neither `npcpos.txt` nor the packed spawn data has a place for 26681. The server puts it at 9150, 102, 25 in its shrine 800E, in the middle of the passage between the hall of the entrance and the one with the way to Seth, 23 meters in front of that way. The nearest monsters stand 9 meters away. The floor data of the client carries a player there from the entrance, which a test walks. The row stands next to the one of Seth. `haroeris-place = [x, y, z]` under `[game.egypt-temple]` moves the god. A place without a floor is refused with a warning in the log. It returns after three hours like the other gods.
- All times, the length of two hours and the 30 minutes. The client has none. The hours of the beginning, the comparison, the rule for a tie and the 30 minutes come from notes of unofficial servers. The text for "nobody" at Haroeris and Seth exists in the client.
- For quests 617 and 623 the same account counts once an hour for the same character, and never the own account. A restart forgets the hour.
- One copy of each shrine, and no message about an opening to players below level 105.
- Warnings 30, 10, 5 and 1 minutes before the ways in open. Those before the end are the ones of `GAMEWORLD_DISAPPEARANCE_TIME`, without the half minute that the message cannot say.
- Protection after entering ends with the first skill.

## Not built

- What points buy. No request that spends them was found.
- Further copies of a full shrine.

## Test with the official client

Use two characters of level 105 or more, one hunter and one thief, both in their outfits. For a quick test set `anubis = [{ every-minutes = 20, for-minutes = 15 }]` and `gates-open-minutes = 2`.

1. Enter the temple through both gates. The point icon must appear at the screen edge, and vanish outside.
2. Click it, and open "Temple area Point" at Kapado. Compare the points and times with the configuration. Check that the gauge of the hunters is the first number. A thief must get a refusal from Kapado.
3. Go to the portal of Selkis at -8049, 1861. It must be visible and name the shrine. Enter and leave.
4. Take off the outfit in a shrine. The character must go to its return point.
5. As a hunter, finish 613. The chat must name 100 points, and the window must show them after a refresh.
6. Wait for the next period. The hunter hears who may enter and gets in. The thief must be refused.
7. Stay inside until the end, once alive and once dead. Read the warnings.
8. Log out inside and return after the end. The character must arrive outside.
9. Enter Haroeris and click the way to Seth. It must show the number of players of 32. Look at the hall of Seth: is the place in the data, behind the edge, reachable in the client?
10. In the shrine of Haroeris look for the god in the hall in front of the way to Seth. It appears three hours after the start of the server. Finish 555, then take 556 from Senmute, defeat Haroeris and hand in its heart. Take 557 and 558 up to their rewards. Let a second player do the same, and sign out and in between two of them.
11. Accept 617 and defeat a thief twice within an hour. Only the first one counts.
