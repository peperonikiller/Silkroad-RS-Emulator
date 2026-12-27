# Events

This page lists the event systems. Each has its own page with the messages, rules, configuration and a test for the official client. The switches are under `[game.systems]` and on by default. None of these systems has passed a test with the official client yet.

| System | Switch | State without any configuration | What the owner enters first |
| --- | --- | --- | --- |
| [Balloon event](balloon-event.md) | `balloon-event` | All day, with free pairs from :50 to the hour | Nothing. `[game.events.balloon]` changes times, chances and gifts |
| [Prize draw](prize-draw.md) | `prize-draw` | Closed, and the owner decides later whether it opens. Event So-Ok has no line for it | A schedule and at least one offer under `[game.events.prize-draw]` |
| [Battle arena](battle-arena.md) | `battle-arena` | Open every day from 19:00 to 22:00, with potions and return scrolls as rewards | Nothing. `[game.arena]` changes times, sizes and rewards |
| [Survival arena](survival-arena.md) | `survival-arena` | Open every day from 19:00 to 22:00, with potions and return scrolls as rewards | Nothing. `[game.arena]` changes times, sizes and rewards |
| [Fortress war](fortress-war.md) | `fortress-war` | Gates, return and taxes work for a fortress with an owner. No fortress has one. The war is not built | Owners under `[game.fortress.owners]` |
| [Capture the flag](capture-the-flag.md) | none | Not built. The data has no places for teams, flag and poles | Places of these objects |
| [Egypt temple](egypt-temple.md) | `egypt-temple` | Two periods a day for each group of shrines, at local times | Nothing. `[game.egypt-temple]` changes the times and can give Haroeris a place |
| [Battlefield of Infinity](battlefield-of-infinity.md) | `battlefield-of-infinity` | Closed. The game data does not say which monsters come, when, or what they reward | The fights under `[game.dungeons]` |
| [Dungeon copies and party calls](dungeon-calls.md) | `dungeon-calls` | Works, but the only dungeon behind it is the Battlefield of Infinity | The same |
| [Dungeon of Vicious Shadows](vicious-shadows.md) | none | Not built. Only the messages are known | Stages, monsters and rewards |
| Christmas socks, below | none | Not built. The owner has not decided yet | See below |

The switch `events` has no effect.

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
