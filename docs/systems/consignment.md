# Consignment

Switch: `consignment` under `[game.systems]`, on by default. While it is off, the server ignores every request on this page except `750E`, which it answers with an empty list as before. The market NPC then has no menu entry for the market.

A player hands goods to the market. Others find and buy them, also while the seller is offline. The seller collects the gold, or takes unsold goods back, whenever they like.

## Opening the window

All of this is read from the client.

1. `B045` carries 64 menu bits (reader `00DC6520`, bits collected at `00DC691B`). Bit 0x21 adds the entry "Access consignment/purchases/settlements." (`00D1AD85`, entry 0x3F, text `SN_NPC_OPEN_MARKET_START` at `00D20198`). Nothing else decides about this entry: no chat text, shop table or NPC name. The bit adds no fields to `B045`.
2. A click on the entry sends `7046` with the NPC and option 0x21 (`00D2E8BF`). In a job outfit the client shows a message instead and sends nothing (`00D2E8D1`).
3. `B046` with success and option 0x21 opens the market window (`00DBF370`, `00DBF4F8`, `00891AA0`). Until then the client opens nothing.
4. Closing the window sends `7507` (`00D452B0`). It does not send `704B`, and opening the window does not close the NPC dialogue. That happens separately.

The server sets the bit for NPC `33343` only, and only while the system is on. The mask is then `0x200000005`. Talk option 0x21 is refused for every other NPC.

The client asks for its own list (`750E`) once per loading screen, not when the window opens. It does so right after `34C6` in the same function (`00FF5497`, `00FF557D`, `0086DA4E`). The server therefore keeps the request until the player has finished loading. Before, it dropped a request that arrived in the same tick as `34C6`, and always dropped it for a dead player.

## The register page needs the player's own ID

When an item is dropped on the register page, the page compares two numbers and gives up without a word if they differ (`00F11B52`). One is the player's current object ID (`019E25AC`). The other is the ID that the page copied when it was created (field +3B8, `00F12ED6`). Nothing changes the copy later.

- **When the ID is set.** Only `3020` sets it (`00DD8480`, `009F4280`). The packet needs the player object, which the client creates while it handles `34A6` (`00DD8640`, `009F1690`). So `3020` cannot come before `34A6`.
- **When the page is created.** In the next frame after `34A6` the client sends `34C6` and creates its windows in the same function (`00FF5350`, `0086BFE0`). It does not wait for an answer. On leaving the world it removes its windows (`0085D2B2`, `0050A2D0`), so each loading screen creates the page again.
- **The fault.** The server sent `3020` as an answer to `34C6`, after the page was created. At the first sign-in the page held 0, later the ID of the sign-in before. A gate or scroll keeps the ID, so after that the page was right. These values were measured in the running client.
- **The order now.** `34A5`, `3013`, `34A6`, `3020`, at sign-in and after every gate, scroll and revival. The client works through all waiting packets before the next frame (`01146470`). Loading the world inside `34A6` takes long enough for `3020` to be waiting by then. That last point is inferred.

## Requests

| ID | Fields | Evidence | Client |
| --- | --- | --- | --- |
| `750E` own list | empty | Read from the client | `00E02DB0` reads the answer |
| `7508` register | u8 count, rows of u8 bag slot, u32 amount, u32 item, u32 category, u64 price | Read from the client | `00F103F0` |
| `7509` take back | u8 0 for everything, or u8 1 and u32 listing | Read from the client | `00F10160` |
| `750A` buy | text seller, u32 listing, u32 item | Read from the client | `00D451A0` |
| `750B` settle | u8 count, u32 listings | Read from the client | `00F07FF0` |
| `750C` search by category | u8 mode, u8 page, u32 category, u8 degree, text | Read from the client | `00D45C80` |
| `750D` search by name | u8 mode, u8 page. Unless the mode is 2: u8 count, u32 items, text | Read from the client | `00D45690` |
| `7506` item details | u8 view, text seller, u32 listing, u32 item | Read from the client | `00F25BC0`, `00F25DA0` |
| `7507` close window | empty | Read from the client | `00D452B0` |

## Replies

Every reply starts with u8 1 for success, or with u8 2 and a u16 code. The codes belong to error category 0x20. Times are 64-bit seconds since 1970.

| ID | Fields after success | Evidence | Client |
| --- | --- | --- | --- |
| `B50E` | u8 count, rows of u32 listing, u8 state, u32 item, u32 amount, u64 price, u64 deposit, u64 fee, u64 end | Read from the client | `00E02DB0` |
| `B508` | u8 count, rows of u8 bag slot, u8 state, u32 listing, u32 item, u64 deposit, u64 fee, u64 end | Read from the client | `00E03F30` |
| `B509` | u8 count, rows of u32 listing, u8 bag slot, item | Read from the client | `00E042B0` |
| `B50A` | u32 listing, u8 bag slot, item | Read from the client | `00E02A40`, `00F1C160` |
| `B50B` | u8 count, u32 listings | Read from the client | `00E04460` |
| `B50C`, `B50D` | u8 rows, u8 pages, rows of u32 listing, text seller, u8 state, u32 item, u32 amount, u64 price, u64 end | Read from the client | `00E04570`, `00F1D3C0` |
| `B506` | u8 view, text seller, u32 listing, item | Read from the client | `00E02CA0` |
| `B507` | none | Read from the client | `00E02C40` |
| `350D` notice | u8 count, rows of u32 listing, u32 item, u8 state, u64 end. No success byte | Read from the client | `00E038B0` |
| `350E` rates | six u32 deposit percentages, six u32 commission percentages. No success byte | Read from the client, except the meaning of the second six | `00E02D80` |

The six percentages in `350E` belong to prices below 1, 10, 100 and 1,000 million, below 10,000 million, and from there on. The register page adds up price times percentage divided by 100 for each row and shows the sum as the deposit (`00F12560`). Without the packet the table is all 0 and the client shows a deposit of 0. The server sends its own percentages before each answer to `750E`, so after every loading screen. No code in the client uses the second six. That they are the commission is inferred. The commission of a listing comes from `B508` and `B50E`.

States are 0 for sale, 1 sold and 2 expired. The client also knows FF for a deleted listing in `350D`. The server never sends it.

An older version of this server wrote the end time in `B50E` with 32 bits. The client reads 64 bits. With an empty list the difference did not show.

## Search by name

The client turns the text into items itself. With two or more letters it lists names that contain the text below the field (`00F1DC80`, `00D71020`). The search button then takes only items whose whole name equals the text, apart from upper and lower case (`00D45690`, comparison at `00D459AC`). If there is none, it sends nothing. So a part of a name finds nothing in the official client, and the player has to pick a name from the list. The server cannot change this.

## Rules

- Registering, taking back, buying and settling need a consignment NPC (`33343`, `NPC_OPEN_MARKET_JUEL`) nearby, a living player and a free bag. Searching and the own list do not.
- A player in a job outfit cannot register, take back, buy or settle. The client stops these players itself (00D2E8D1) and has no error number for it, so the server uses the general refusal of each request.
- Goods follow the same rules as goods in a trade. Only a whole bag slot can be registered, because the client clears the whole slot.
- A used pet scroll never leaves the bag. The pet's own bag belongs to that scroll.
- A listing keeps the upgrade level, variance, magic options, advanced level, sockets and durability of the item.
- The server uses its own category for an item, from the same table as the client. The category in the request is not used.
- A character has at most ten listings, sold and expired ones included.
- Each change is one transaction that locks the character first and the listings second. The bag and the gold of the player stay locked until it is stored.
- A listing is sold once. A second buyer waits for the first one and then reads that it is gone.
- Characters of the same account cannot buy from each other.
- Registering costs a deposit. A sale pays the price and the deposit back, minus the commission. Taking goods back does not return the deposit. The client's texts say the same.
- Goods come back into the first free slots. If they do not all fit, none come back.
- A seller who is online gets `350D` when something is sold. Everybody else sees it in the own list.
- After a lost answer to COMMIT the player is disconnected. The next login loads what the database holds.

## Local choices

- Deposit 1 percent and commission 3 percent of the price, rounded down. These are the defaults of the cluster settings `consignment_register_fee_pct` and `consignment_sell_fee_pct`, which this server does not read yet.
- A listing sells for 7 days.
- The highest price is 10,000,000,000.
- Nothing is ever deleted. The client's text says that unsold goods and unclaimed gold are deleted 28 days after registration. Losing items should be a decision of the owner of the server.
- Search results are sorted by price.
- A search by degree also shows items that have no degree.
- There is no `350D` when a listing expires. The own list shows it.

## Remaining time in the window

The client shows the minutes from its own clock to the end time (`00F265AC`, `00F2660D`). It sets that clock from the packed time in `3013` and reads it as local time of the player's computer. It also marks it as summer time at each step (`00821230`), which takes off one hour three times in winter in zones that have summer time. The server sends UTC in `3013`. In New York in December the client's clock is therefore 5 - 3 = 2 hours ahead, and seven days show as 9,960 minutes instead of 10,080. That is the value seen in play.

The end time itself is correct, and the server sells for the full seven days. No end time would look right in every time zone, and a different time in `3013` would change the client's clock everywhere. So the server leaves both alone.

## Order after a change

The new gold (`304E`) goes out before the answer to a change. The search page shows the player's gold as "Amount" and reads it once, while it handles `B50A` (`00F1C3D3`, `00F1FA00`). With the gold behind the answer the amount was one purchase late.

## Inferred

- The page number starts at 0. The client sets it to 0 for a new search.
- The categories come from `fmntidgroupmapdata.txt` in the client data. If the file is missing, the server logs a warning and starts, but no item can be registered.
- The market needs an NPC. The client does not send which one was used. It does not have to be selected, so an open or closed NPC dialogue makes no difference.
- `34C6` and `750E` usually reach the server in the same tick. Both are sent by one client function, but no capture was made.
- The state in the answer to `7508` is 0.

## Unknown

- The text in `750C` and `750D` is what the player typed. In `750D` the client also sends the items with that name, and the server searches for those. `750C` is sent only when the text field is empty (`00F1EF5B`), so the server ignores its text.
- Degree 21 stands for special items. Which items belong there is unknown, so this search finds nothing.

## Migration

`20261227000002_consignment.sql` adds the table `consignment_listings`.

## Test without the official client

`tools/recovery/Test-Recovery1696.ps1 -Market` starts a separate server and database. Every login and every arrival in all scenarios of this script checks that `3020` with the right ID follows `34A6` directly. The market scenario logs in next to the market NPC, asks for the own list right behind `34C6`, opens the menu and the window, registers a stack, logs in again and takes it back.

## Test with the official client

1. Apply the migration and restart the agent. Log in A and B on different accounts and go to Consignment Merchant Juel in Jangan. Click the NPC. The menu has three entries: talk, "Access consignment/purchases/settlements." and end. The new entry opens the market window. Close the window and the dialogue and open both again. In a job outfit the entry only shows a message.
2. Do this right after a fresh start of the client, without using a gate or scroll first. A registers a stack for 1,000 gold. The slot becomes empty and A pays 10 gold. The price window shows the same deposit of 10 before.
3. A logs out. B searches by category and by name. For the name, type a part and pick an entry from the list below the field. B finds the stack. The price, amount and end date are right.
4. B looks at the item, then buys it. It appears in the first free slot. B pays 1,000 gold, and "Amount" shows the new gold at once.
5. A logs in. The list shows the listing as sold. A settles and receives 980 gold.
6. A registers another item and takes it back. The item returns and the deposit does not.
7. A registers an item while B has it in the search results. A takes it back. B tries to buy it and gets an error. Nothing moves.
8. A stays online while B buys something of theirs. A gets a notice.
9. Restart the server. Log in again with a listing open. The own list shows it without any other action. Travel through a gate and look again.
10. Set `consignment = false` and restart. The menu of the NPC has only talk and end.
