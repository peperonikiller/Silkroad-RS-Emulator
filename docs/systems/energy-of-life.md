# Energy of life

Items 23448 to 23451, 1st to 4th degree. **Not built.** The server refuses them as before and keeps the item. This page has what was read and what is missing.

## What the items are (read)

| Item | Level | Columns 34, 35 | Gold | Longer berserk |
| --- | ---: | --- | ---: | ---: |
| 23448 | 95 | 769, 1 | 200,000 | 5 s |
| 23449 | 100 | 769, 2 | 250,000 | 8 s |
| 23450 | 105 | 769, 3 | 300,000 | 11 s |
| 23451 | 110 | 769, 4 | 350,000 | 14 s |

Each is a package of type 3,3,13,14. Its second parameter text names two parts that run for 3600 seconds:

- `UIL1:ITEM_ETC_SECOND_HWAN,A,3600,1`: item 23441, a refill of five berserk points like type 3,3,1,8, with a reuse time of 20 minutes in group C9.
- `UIU1:ITEM_ETC_INCREASE_HWAN_TIME_01` to `_04`: items 23442 to 23445 of type 3,3,3,10 with the four letters `pht` and the seconds from the table. The client shows "Berserker time %d sec. increased" (`01042313`).

## How the client starts them (read)

1. The item in the bag is used with a plain 704C, u8 slot and u32 type (`008872EA`, `00887B4E`, `008883A3`). Nothing follows.
2. While it runs, the refill is an entry of a separate item list, not of the bag. The client uses it with 715F: u32 first word and u32 second word of the entry (`00D3D590`). The berserk macro looks for one of the four package names in that list first, and uses a new package only if the list has none (`006DBCC8` to `006DBD29`, `006DBE4F`). It does so while the player has fewer than five points.
3. B15F answers 715F, see [companions](companions.md).

## What is missing

- **A store for running effects** with icon messages 325F and 3261. The branch `fix/world-gates-uniques` has one in `game/boosters.rs`, only for experience. Its table allows kinds 1 and 2 only, so berserk time needs a kind of its own, a migration and seconds in place of a percentage. `game/hwan.rs` then adds these seconds to its fixed 60.
- **The separate item list.** The message that fills it has not been found. Without it the refill cannot be used, so an item sold for 200,000 gold would give only half of its effect.
- **The 769 requirement.** Columns 34 and 35 hold a requirement next to the level. That it means the berserk title of the same number is inferred.
- **The A in the first part,** and whether 1 is the number of uses at a time. Inferred: the refill can be used again every 20 minutes for one hour.
