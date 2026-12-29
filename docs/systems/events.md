# Events

This page lists the event systems. Each has its own page with the messages, rules, configuration and a test for the official client. The switches are under `[game.systems]` and on by default. Each page says what was tried with the official client.

| System | Switch | State without any configuration | What the owner enters first |
| --- | --- | --- | --- |
| [Balloon event](balloon-event.md) | `balloon-event` | All day, with free pairs from :50 to the hour | Nothing. `[game.events.balloon]` changes times, chances and gifts |
| [Prize draw](prize-draw.md) | `prize-draw` | Closed, and the owner decides later whether it opens. Event So-Ok has no line for it | A schedule and at least one offer under `[game.events.prize-draw]` |
| [Battle arena](battle-arena.md) | `battle-arena` | Open every day from 19:00 to 22:00, with potions and return scrolls as rewards | Nothing. `[game.arena]` changes times, sizes and rewards |
| [Survival arena](survival-arena.md) | `survival-arena` | Open every day from 19:00 to 22:00, with potions and return scrolls as rewards | Nothing. `[game.arena]` changes times, sizes and rewards |
| [Fortress war](fortress-war.md) | `fortress-war` | Open for the Bandit fortress, every Sunday from 20:00 to 22:00. The other three fortresses are closed | Nothing. `[game.fortress]` changes the fortresses and the schedule |
| [Capture the flag](capture-the-flag.md) | `capture-the-flag` | Registration for 10 minutes every two hours, from midnight on | Nothing. `[game.capture-the-flag]` changes times, sizes and rewards |
| [Egypt temple](egypt-temple.md) | `egypt-temple` | Two periods a day for each group of shrines, at local times | Nothing. `[game.egypt-temple]` changes the times and can move Haroeris |
| [Battlefield of Infinity](battlefield-of-infinity.md) | `battlefield-of-infinity` | Closed. The game data does not say which monsters come, when, or what they reward | The fights under `[game.dungeons]` |
| [Dungeon copies and party calls](dungeon-calls.md) | `dungeon-calls` | Works, but the only dungeon behind it is the Battlefield of Infinity | The same |
| [Dungeon of Vicious Shadows](vicious-shadows.md) | `vicious-shadows` | On | The way to a ticket |
| [Weekend gifts of So-Ok](../npc-quests.md#weekend-gifts-of-event-so-ok) | `weekend-gifts` | Three scrolls in the hours 11, 15, 19 and 23 on Friday, Saturday and Sunday, once per account, hour and day | Nothing. `[game.events.weekend-gifts]` changes days and hours |
| Christmas socks, below | none | Not built. The owner has not decided yet | See below |

The switch `events` has no effect.

## Notices of 300C that are not sent

The handler is `00D9E880` with the jump table `00DA2724`. These kinds announce something that this server does not have:

| Kind | Client address | What it announces | Why it is not sent |
| --- | --- | --- | --- |
| `0C07` | `00D9FBDA` | Guild badge event of 2005, Blue Dragon to Turtle | No such event |
| `0C0E`, `0C0F` with 1, 2, 4, 5 or 6 | `00DA0198`, `00DA04A8` | Start and end of a period with more gold, more items, more job experience, more party experience or giants | These rates are fixed in the configuration |
| `0C14`, `0C15` | `00D9E91F`, `00D9EAF2` | Minutes until Roc fights, rages and flies away | Here the Roc (3877) stands on the peak of Mount Roc like other uniques, see [quest places](../npc-quests.md). It has no such phases |
| `0C16` | `00D9EC03` | Any text by its key, used with the `UIIT_MSG_QUEST_ROC_*` texts | The texts are about the same phases of the Roc |
| `0C1C` | `00DA1D16` | Any text by its key, in the chat (1) or as a banner (2) | No text is known to belong to it |
| `0C1D` | `00DA1E99` | End of investments and start and end of the consignment of a whole profession, per town | Here each consignment belongs to one character and has its own 30 minutes |
| `0C1E` | `00DA261A` | Minutes until Death Bone flies away | Death Bone never appears |

Kind `0C0E` with 3, "Experience point increase event has begun.", and `0C0F` with 3, "... has ended.", are sent for the hour of more experience that the Snowflake goal of the winter event starts. Everybody in the world gets each of them once. More time for a running bonus is no new start. A player who comes later is not told. After a restart during that hour the start is announced again.

## Not built: Christmas socks

A player would give Event So-Ok (`NPC_CH_EVENT_KISAENG1`) a red sock and get a gift. The owner has not decided whether this event comes back, so the server ignores the request and never sets its menu bit. The messages were read completely:

| ID | Direction | Layout | Client address |
| --- | --- | --- | --- |
| `B045` | Reply | NPC menu bit `15` shows the entry | `00D1F5B0`, `00D2B060` |
| `70ED` | Request | empty | `00D47DA0` |
| `B0ED` | Reply | `1`, or `2` and u16: 3 no socks, 4 no room in the bag | `00DC6290` |

The greeting names So-Ok (`00D17AD0`). The item is `ITEM_ETC_E041225_RED_SOCKS` (3657). The game data has no drop, shop or quest that gives it, and no list of gifts. The owner would have to choose the dates, the source of the socks and the gifts.

## Rules for all events

- Schedules, monsters and rewards are not guessed. A system without them stays closed and its NPC entry stays hidden.
- Fights between players happen only as free PvP or in a contest that the owner approved, outside towns. `hostile_action_allowed` decides.
