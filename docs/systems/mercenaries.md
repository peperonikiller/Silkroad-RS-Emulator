# Guild mercenaries

Switch: `guild-mercenaries` under `[game.systems]`, on by default. While it is off, a scroll is refused and stays in the bag. No migration.

A guild master calls a mercenary with a scroll. It follows the master and fights the monster that the master fights. The abilities for gold and guild points (`7259`) are closed.

**No shop sells the scrolls.** `refshoptab.txt` has only the tabs 1 and 3 of the guild managers. The tab 2, where they would be, is missing (IDs 1992, 1995, 1998 and 2001), and `refshopgoods.txt` has no package with a scroll. So only a game master can create one. The price in the item data is 100,000 gold and 5,000 guild points.

**The official 1.696 client does not send the request.** For every item of type 3.3.12.1 it writes "You are not allowed to use the items." itself and stops (`00C91E6A` to `00C91E9A`), whatever the rank, race or level. This was seen in the play test of 28 December 2026 too, 5 of 5 times. So nobody can call a mercenary with that client, and the server cannot change it. What follows works for a client that sends `704C`. A refusal by the server is in the log as "Refused a mercenary scroll".

## How it works

| Packet | Use | Client address |
| --- | --- | --- |
| `704C` | Slot and item word, nothing behind | `00885220` |
| `30C8` | The window of the mercenary, as for a horse | `00754ED0` |
| `30C9` with change 1 | The mercenary is gone | |
| `3015`, `3019` | The bytes of every character, then ansi name of the master, u8 job, u8 state, u32 character model, u32 world ID of the master | `009D27D0`, `009D1E90` |
| `B070` | Its blows, with the mercenary as the attacker | |

The model number is the one of the master, because the data has no model of its own for mercenaries.

- The scrolls 9276 to 9281 call Chinese mercenaries, 10378 to 10386 European ones. Each kind has a character for every level from 1 to 140. The server takes the level of the master.
- Only the guild master can use a scroll (`18CB`), and only for their own race (`18D2`). Not with a PvP cape (`18C8`), not beside another kind (`18C9`), and not over the largest number (`18A8`). A refused scroll stays in the bag.
- Mercenaries strike the monster that the master struck last, otherwise the one that attacks the master. Experience and loot belong to the master, as with attack pets. They never fight players or guards, and not in towns.
- They disappear while the master is away, travels, wears a cape, or is in an arena, a dungeon or a copy of a map. The time runs on, and they come back with the master. A master who hands over the guild loses them. A restart of the server ends them.

Local choices:

| Choice | Value | Where |
| --- | --- | --- |
| How many at a time | 2 | `most` under `[game.guild-mercenaries]` |
| How long | 20 minutes. **Inferred** from the 20 in column 118 of every scroll | `minutes` under `[game.guild-mercenaries]` |
| One scroll calls one mercenary | | `mercenaries.rs` |
| Nobody can hit them. The client would let enemies of the master attack them (`009D1500`) | | `mercenaries.rs` |
| Range in which they fight | 500 | `mercenaries.rs` |

The client has no orders for them: the window `00AC7440` offers neither attack nor follow for this type.

## Ability requests and refusals

With `guild-extras` enabled, the agent answers `7259` with a refusal. A guild member targeting a nearby NPC receives permission denied (`4C52`), including for reset and repeated requests. No guild returns `4C25`, a missing, mismatched or distant target returns `4C60`. The handler never queues a purchase, changes a guild or deducts gold. The menu remains hidden. With the switch off, the request follows the other guild extras and receives no reply.

| ID | Direction | Layout | Client address |
| --- | --- | --- | --- |
| `7259` | Request | u32 NPC, u8 ability | `00D2CCD5` |
| `B259` | Reply | `1` and u8 ability, or `2` and u16 error | `00DE30A0` |

| Ability | Meaning |
| --- | --- |
| 1 | Defence |
| 2 | Attack |
| 4 | Hit and parry |
| 8 | HP |
| 10h | Resistance |
| 0 | Reset all |

- The guild needs level 4 (`00D26C90`) and can have two abilities (`00D27F40`). One costs 500,000 gold and 50,000 guild points. The reset costs 500,000 gold. The English button at row 1455 of `textuisystem_1500.txt` says 100,000 guild points, while the Korean button and English guide `SRO_GGW_GDG_SOLDIER` say 10,000. No server debit was verified.
- Guild errors (`00CD8A19`) include permission denied (`4C52`), both slots occupied (`4C53`), duplicate ability (`4C54`) and transfer of leadership blocked by a summon (`4C55`).
- The menu entry is action `23h`. `00D1C7F0` adds it with the menu bits `13h` and `14h` at the leaders of the hunter and thief dens (`NPC_SD_M_AREA_HUNTER`, `NPC_SD_T_AREA_THIEF`), if the job of the player fits (`00D19E6A`, `00D19F99`). An earlier version of this page called them NPCs of a fortress area. That was wrong.
- The same bit opens seven entries at once (`1Eh` to `24h`). Six of them are not built.

They stay closed because nothing says how strong an ability is. The client has only the names. An ability would take 50,000 guild points for a made-up effect, and the menu would show six entries without a function.

## Test with the official client

1. Create scroll 9276 (Chinese master) or 10378 (European master) with a game master account and use it as a guild master. A mercenary with the name of the master should appear, and its window should open.
2. Attack a monster. The mercenary should run there and strike. A second player should see it walk and strike.
3. Use a second and a third scroll. The third should be refused with a text.
4. Put on a PvP cape. The mercenaries should disappear, and come back without the cape.
5. Use a return scroll and sign in again. They should come back until 20 minutes are over.
