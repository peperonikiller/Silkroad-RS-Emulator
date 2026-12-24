# Events

This page lists the event systems. Each has its own page with the messages, rules, configuration and a test for the official client. All switches are under `[game.systems]` and on by default. None of these systems has passed a test with the official client yet.

| System | Switch | State without any configuration | What the owner enters first |
| --- | --- | --- | --- |
| [Balloon event](balloon-event.md) | `balloon-event` | Open for ten minutes in every hour, with small gifts | Nothing. `[game.events.balloon]` changes times, chances and gifts |
| [Prize draw](prize-draw.md) | `prize-draw` | Closed. Event So-Ok has no line for it | A schedule and at least one offer under `[game.events.prize-draw]` |
| [Battle arena](battle-arena.md) | `battle-arena` | Open every day from 19:00 to 22:00, with potions and return scrolls as rewards | Nothing. `[game.arena]` changes times, sizes and rewards |
| [Survival arena](survival-arena.md) | `survival-arena` | Open every day from 19:00 to 22:00, with potions and return scrolls as rewards | Nothing. `[game.arena]` changes times, sizes and rewards |
| [Fortress war](fortress-war.md) | `fortress-war` | Gates, return and taxes work for a fortress with an owner. No fortress has one. The war is not built | Owners under `[game.fortress.owners]` |
| [Capture the flag](capture-the-flag.md) | `capture-the-flag`, no effect | Not built. The data has no places for teams, flag and poles | Places of these objects |
| [Egypt temple](egypt-temple.md) | `egypt-temple`, no effect | Not built. The data has no rules for points | Rules for earning and spending points |
| Dungeons, below | `vicious-shadows`, `battlefield-of-infinity`, no effect | Not built | See below |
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

## Not built: dungeons

| ID | System | Request | Reply | Client address |
| --- | --- | --- | --- | --- |
| `766A` | Dungeon of Vicious Shadows | u8, sometimes u32 | `B66A`: u8 kind, then many shapes, not read completely | `00D2F367`, `00866E6D`, `00E05DE0` |
| `7588` | Battlefield of Infinity | u8, u32 NPC | `B588`: u8, u8, and a u16 code if the second is 2 | `00D2EC51`, `00866CB9`, `00E0A760` |

The client has the texts and windows. The server would need separate copies of a map for each group. The owner would have to supply the monsters and their order, time limits, entry limits and rewards. The menu bits stay unset.

## Rules for all events

- Schedules, monsters and rewards are not guessed. A system without them stays closed and its NPC entry stays hidden.
- Fights between players happen only as free PvP or in a contest that the owner approved, outside towns. `hostile_action_allowed` decides.
