# Stalls

Switch: `stalls` under `[game.systems]`, on by default. While it is off, the server ignores every request on this page.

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
- The stall is limited to towns. The client has a text only for the stall network that asks for a town.

## Decorations

The u32 in `30B8` and in the spawn is an item ID. The client loads the model of that item in place of the plain stall (`00D9C465`, `00A13BE8`). 0 is the plain stall. There are eight such items of type 3/3/3/4: 3847 to 3850 and 35482 to 35485. Their text says that the stall shows the decoration permanently after its use.

- The player uses one from the bag with `704C`. The item and the entry in `character_stall_decorations` are one transaction (migration `20261231231000_stall_decorations.sql`).
- A new decoration replaces the old one. The one that is shown already is refused and stays.
- The bag is locked while the stall stands, so a stall never changes its look while it is open.

## Inferred

- The price is for the whole amount in a place, not for one piece. The client text does not settle this. Check it first.
- The size of the visitor limit and the price limit come from client texts.

## Stall network

Switch: `stall_network`. It also needs `stalls`. While it is off, the server ignores `7461`, `7462` and `7463`.

A player in any town searches the goods of all open stalls and buys them from a distance.

| ID | Direction | Layout | Evidence | Client |
| --- | --- | --- | --- | --- |
| `7461` search | request | u8 kind (1 first search, 2 later search, 3 another page), u8 page from zero, u32 category, u8 degree (0 is any) | Read from the client | `00D48AC0`, `00CB5D90` |
| `B461` result | reply | u8 1, u8 rows, u8 pages, then the rows if pages is not zero; or u8 2, u16 code | Read from the client | `00DEB330` |
| Row in `B461` | | item, u32 owner, text seller, u8 place, u16 quantity, u8 level, u64 price, u64 offer | Read from the client | `00CB2EC0` |
| `7462` window closed | request | empty | Read from the client | `00D48BA0` |
| `B462` | reply | u8, not used by the client | Read from the client | `00DEB5F0` |
| `7463` buy | request | u32 owner, u8 place, u64 price, u16 quantity, u8 level, u64 offer | Read from the client | `00D48990`, `00CB4A50` |
| `B463` bought | reply | u8 1; or u8 2, u16 code | Read from the client | `00DEB240` |

A page has 15 rows. Error codes are those of the stall. Codes 1 to 5 in `B463` would select error category `1A`, so the server does not use them. Code `3C58` says that the network works only in town.

### Which fields the server may use as keys

The class of the window (`00CAF000` to `00CBE000`) was searched completely for the fields of a row.

- The window shows the item, the quantity, the level and the price (`00CBC590`), and sorts by them (`00CB7300`). The seller name is for the whisper button (`00CB57C0`).
- The first u32, the u8 after the name and the last u64 are only copied (`00CAF300`, `00CB0720`), compared to find the bought row again (`00CBB380`), read and sent. Nothing shows or changes them.

So these three belong to the server. They hold the ID of the owner, the place in the stall and a number for the offer.

### Rules

- Every open stall is listed. The client has texts that ask the owner, but no code uses them. Its writer for `70BA` knows kind 4, but none of its 14 callers sends it: they pass 1, 2, 3, 5, 6 and 7. The owner therefore cannot choose.
- The server finds category and degree itself, with the table of the consignment. Items without a category are not listed.
- Every offered or changed good gets a new offer number. `7463` must name the present number, price, quantity and level. After a change, even back to the same price, an old row buys nothing.
- A purchase through the network and one at the stall use the same function and the same transaction. One purchase per stall runs at a time. The other buyer gets an error.
- The buyer must be in town, alive and without another open window that uses the bag. The same account cannot buy from itself.
- The client puts the item of the row into its first free bag slot (`00CB0FC0`). The server does the same. The owner gets the ordinary `30B7`.
- A new page clears the selected row (`00CB8E40`, `00CB12F0`), and `B463` needs that row to find the item (`00CB0FC0`). While a purchase is being saved, a search or another page therefore waits and is answered after `B463`. It is not refused: only a page ends the wait that keeps the client from turning pages (`00CB33DC`, `00CB5FA0`).
- In a job outfit both sides are shown with the alias.

### Local choices for the network

- The cheapest offers come first.
- Ten seconds between two searches, as the client text says. The server accepts a search after 9.5 seconds. Another page comes at the earliest 0.2 seconds after the last one. A quicker request waits.
- No purchase within 0.5 seconds after a new page. The client may have sent it before the page arrived.
- An early search is answered with the code for busy (`3C16`), whose text speaks of opening a shop.

### Inferred for the network

- The level of a row is the required level of the item. The client only prints the number.

### Owner decision

The client has the text "1% of the sold item will be paid as commission", but no code uses it, and the owner would not see the deduction. The server takes no commission. Recommended: keep it so.

## Known limit

The client keeps pages it has already received. Turning to one of them sends nothing to the server and also clears the selected row (`00CB33D0`). If that happens while a purchase is being saved, the client does not show the bought item until the next login. The item is in the bag on the server.

## Unknown

- The meaning of the mode in `70BA` kind 4, `B0BA` kind 4 and `B0B3`. The server always sends 0.
- The texts of error category `1A`.

## Test with the official client

1. Log in two characters A and B in the same town.
2. A opens a stall with a title. B sees the title above A.
3. A adds a stack of 10 potions with 5 offered for 1,000 gold, then opens the stall.
4. B enters. Both see each other. Both write in the stall chat.
5. B buys. Expect 5 potions in the first free slot of B, 5 left for A, and 1,000 gold moved. If the window of B showed another total, the price is per piece.
6. Log both out and in again. Items and gold are the same.
7. A tries to walk, drop an item and use a potion while the stall is open. Nothing happens.
8. A closes the stall while B is inside. The window of B closes and the title disappears.
9. Log in C near an open stall. C sees the title right away.
10. Use a stall decoration, open a stall and compare its look for A, B and C. Log in again and open another stall.

For the stall network:

1. A opens a stall with 5 potions for 1,000 gold. B stands in another town and opens the stall network.
2. B searches the category of the potion. The row shows name, quantity 5, level and price.
3. B buys it. Expect the potions in the first free slot of B, 1,000 gold moved, and an empty place in the stall of A. Log both in again and compare.
4. B searches again and keeps the row. A closes the stall for changes, sets another price and opens it. B buys the old row. Expect an error and no change.
5. B leaves the town and searches. Expect "Stall network can only be used in town."
6. Offer more than 15 goods of one category in several stalls and turn the page.
