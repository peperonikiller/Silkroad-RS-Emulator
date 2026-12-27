# Energy of life

Items 23448 to 23451, 1st to 4th degree. For one hour a berserk lasts longer, and the player gets one free potion with five berserk points. Not yet played in the official client.

## What the items are (read)

| Item | Level | Columns 34, 35 | Gold | Longer berserk |
| --- | ---: | --- | ---: | ---: |
| 23448 | 95 | 769, 1 | 200,000 | 5 s |
| 23449 | 100 | 769, 2 | 250,000 | 8 s |
| 23450 | 105 | 769, 3 | 300,000 | 11 s |
| 23451 | 110 | 769, 4 | 350,000 | 14 s |

Each is a package of type 3,3,13,14. Its second parameter text names two parts that run for 3600 seconds:

- `UIL1:ITEM_ETC_SECOND_HWAN,A,3600,1`: item 23441, a refill of five berserk points like type 3,3,1,8, with a reuse time of 20 minutes in group C9. The numbers are a period in seconds and the uses in one period. The Premium packages have the same form with a day and one revival. The package runs for one period, so there is **one** refill (inferred).
- `UIU1:ITEM_ETC_INCREASE_HWAN_TIME_01` to `_04`: items 23442 to 23445 of type 3,3,3,10 with the four letters `pht` and the seconds from the table.

## Messages (read)

| ID | Layout | What the client does |
| --- | --- | --- |
| 704C | u8 slot, u32 type | Uses the package from the bag (`008872EA`) |
| 325F | u32, u32 item, u32 letters, u32 value, u32 seconds | With `pht` the berserk gauge gets that many more seconds (`009F9E80`, `00C13DC0`). No icon, as the fourth parameter of these items is -1 |
| 3261 | u32, u32 item, u32 letters | With `pht` the seconds go back to 0 (`00E04C40`) |
| 3159 | u32 package, u32 seconds left, u32 item, u8 uses | Shows the icon of the package and keeps the refill in a list of its own, not in the bag (`00DF9C00`). It does not overwrite an entry |
| 315B | u32 package, u32 item | Removes both (`00DF9CE0`) |
| 715F | u32 package, u32 item | The refill, from the hotkey or the berserk macro (`00D3D590`) |
| B15F | u8 1, u32 package, u32 item, or u8 2, u16 code | A success takes one use off. The code is shown like that of B04C (`00DF9E80`) |

The macro does not look at the uses left. It asks again while the player has fewer than five points, so the server refuses with 187A.

## What the server does

- **Berserk level.** Columns 34 and 35 ask for a [berserk level](test-arena.md) of 1 to 4. No other item does. The client does not check it before it sends the request. The server refuses a level that is too low with `18F7`, and the item stays in the bag. That error is read: "Insufficient ... Berserk Level". That 769 means this level is inferred: nothing in the client compares it.
- The berserk itself asks for no level. Its data has no such requirement.
- `game/boosters.rs` stores the package with the experience scrolls, in `character_boosters` as kind 3. `percent` holds the seconds, `refills` the potions left. It runs in real time, also while the player is away.
- A second package is refused while one runs (1894).
- `game/hwan.rs` adds the seconds to the 60 of a berserk that starts while the package runs. A berserk that already runs stays as it is.
- The refill and the new points are one transaction. It is refused with five points, during a berserk, and when none is left.
- 315B and 3159 are sent again after each loading screen.

## Open

- **The A in the first part.** It is A in every package.
