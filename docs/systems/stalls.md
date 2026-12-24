# Stalls

Switch: `stalls` under `[game.systems]`. While it is off, the server ignores every request on this page.

A player sells goods from the own bag at a spot in town. Up to eight visitors look at the goods and buy.

## Requests

| ID | Fields | Evidence | Client |
| --- | --- | --- | --- |
| `70B1` create | text title, text greeting | Read from the client | `00D45DE0` |
| `70B2` close | empty | Read from the client | `00D3D380` |
| `70B3` enter | u32 owner | Read from the client | `00D41AA0` |
| `70B4` buy | u8 place | Read from the client | `00D484D0` |
| `70B5` leave | empty | Read from the client | `00D41DD0` |
| `70BA` update | u8 kind, then the fields below | Read from the client | `00D48580` |

| Kind in `70BA` | Fields |
| --- | --- |
| 1 change | u8 place, u16 amount, u64 price |
| 2 add | u8 place, u8 bag slot (the first is 17), u16 amount, u64 price, u32 category |
| 3 remove | u8 place |
| 4 stall network | u8 mode |
| 5 state | u8, 1 is open and 0 is under construction |
| 6 greeting | text |
| 7 title | text |

## Replies and announcements

Every reply starts with u8 1 for success, or with u8 2 and a u16 code. The codes belong to error category 10.

| ID | Fields after success | Evidence | Client |
| --- | --- | --- | --- |
| `B0B1` created | none | Read from the client | `00DA30C0` |
| `B0B2` closed | none | Read from the client | `00D9B4E0` |
| `B0B3` entered | u32 owner, text greeting, u8 state, u8 network mode, goods, u8 count, u32 visitors | Read from the client | `00D9E280` |
| `B0B4` bought | u8 place | Read from the client | `00D99810` |
| `B0B5` left | none | Read from the client | `00DA27C0` |
| `B0BA` updated | u8 kind. 1: place, amount, price. 2 and 3: goods. 4 and 5: u8. 6: text. 7: nothing | Read from the client | `00DA2AA0` |

| ID | Fields | Evidence | Client |
| --- | --- | --- | --- |
| `30B7` event | u8 1 and u32 visitor left, u8 2 and u32 visitor entered, or u8 3, u8 place, text buyer, goods | Read from the client | `00D9BBE0` |
| `30B8` stall appears | u32 owner, text title, u32 decoration | Read from the client | `00D9C270` |
| `30B9` stall disappears | u32 owner, u16 reason. The client does not use the reason | Read from the client | `00D9BB30` |
| `30BB` new title | u32 owner, text title | Read from the client | `00D9C4F0` |

Goods are rows of u8 place, item, u8 bag slot, u16 amount and u64 price. A place of `FF` ends the list.

The spawn of a player carries the stall for people who arrive later. The byte at `+0x539` of the character is 3 for a stall. Only then does `00A114E0` read a text title and a u32 decoration between the guild and the next byte.

Stall chat uses chat type 9. The server passes it to the owner and to the visitors.

## Rules

- A stall opens in town, on foot, and only with a free bag: no trade, shop, storage or unsaved item change.
- Nobody opens a stall in a job outfit (error `3C3B`). Buying in the outfit is allowed, and the owner then sees the alias.
- Trade goods exist only in a transport and cannot be offered.
- The whole bag of the owner is locked while the stall stands. The server drops requests to walk, fight, ride, travel, talk to an NPC or open the storage.
- Goods follow the same rules as goods in a trade. A used pet scroll never leaves the bag, because the pet's own bag belongs to it. One bag slot is offered once. The price is 1 to 1,000,000,000.
- The owner edits goods only while the stall is under construction. Visitors enter and buy only while it is open.
- A purchase checks the goods, the gold and the bag space again. Item and gold of both characters change in one transaction. One purchase per stall runs at a time.
- The client puts a bought good into the first free slot and does not merge stacks. The server does the same.
- The stall closes when the owner closes it, dies, moves, teleports, starts to log out or disconnects. A purchase that is being saved finishes first.
- After a lost answer to COMMIT both players are disconnected. Their next login loads what the database holds.
- A crash of the server only ends the stall. The goods never left the bag.

## Local choices

- Visitors enter within 10 m and are sent out beyond 20 m.
- After an edit, buying starts two seconds after the stall opens again, because `70B4` names only the place.
- A title has at most 64 UTF-16 units.
- Decoration is always 0.
- The stall is limited to towns. The client has a text only for the stall network that asks for a town.

## Inferred

- The price is for the whole amount in a place, not for one piece. The client text does not settle this. Check it first.
- The size of the visitor limit and the price limit come from client texts.

## Unknown

The stall network is not built: `7461` search, `7462` close window and `7463` buy stay unhandled.

| ID | Layout that was read | Client |
| --- | --- | --- |
| `7461` | u8 type, u8 page, u32 category, u8 degree | `00D48AC0` |
| `B461` | u8 1, u8 rows, u8 pages, rows of item, u32, text, u8, u16, u8, u64, u64 | `00DEB330`, `00CB2EC0` |
| `7463` | u32, u8, u64, u16, u8, u64, copied from the row | `00D48990` |

The meaning of the first u32, the second u8 and the last u64 in a row is not established. A wrong guess there could sell the wrong item. See [request identification](request-identification.md) for what is known since. The owner's choice to join the network is answered with mode 0, which means not listed.

## Test with the official client

1. Turn on `stalls` and restart the agent. Log in two characters A and B in the same town.
2. A opens a stall with a title. B sees the title above A.
3. A adds a stack of 10 potions with 5 offered for 1,000 gold, then opens the stall.
4. B enters. Both see each other. Both write in the stall chat.
5. B buys. Expect 5 potions in the first free slot of B, 5 left for A, and 1,000 gold moved. If the window of B showed another total, the price is per piece.
6. Log both out and in again. Items and gold are the same.
7. A tries to walk, drop an item and use a potion while the stall is open. Nothing happens.
8. A closes the stall while B is inside. The window of B closes and the title disappears.
9. Log in C near an open stall. C sees the title right away.
