# Item coupons at Gori

Switch: `item-extras` under `[game.systems]`, on by default. While it is off, the request is ignored without a reply and the NPC menu looks as before.

A player trades a coupon for an item at Magic POP Guide Gori (`NPC_CH_GACHA_OPERATOR`). It needs no migration. The [second part](#another-kind-of-weapon-or-armour) covers the exchange of a weapon or armour piece for another kind.

## Messages

"Read" means that the layout was read completely from the client function at the given address. All numbers are little endian. Slots are raw bag slots, so the first bag slot is 17.

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `B045` | Reply | NPC menu bit `29` shows "Exchange items." | Read | `00D1B782` |
| none | none | The client opens window `10A` by itself. No request tells the server | Read | `00EC5930` |
| `7591` | Request | u32 group, u8 slot of the coupon. A coupon with a choice adds a u32 item | Read | `00EC5BDE` |
| `B591` | Reply | `1`, u8 slot, u16 coupons left | Read | `00EC4740` |
| `B591` | Reply | `2`, u16 error. The texts are those of `B034` (`00CD6ED0`) | Read | `00EC4740` |

`B591` only changes the coupon. The new item comes first, in a `B034`.

## Data

Both tables are in `server_dep/silkroad/textdata` of `Media.pk2`. The client loads them at `0090C750`.

| Table | Columns |
| --- | --- |
| `refgift_exchangecoupon.txt` | in use, group, coupon item, mode. Mode 2 draws an item, mode 3 lets the player choose, mode 1 has one coupon and no items |
| `refgift_exchangeitem.txt` | group, item, amount (always 1), choice flag, percent, kind, properties |

The column names are inferred from the values and from how the client uses them. The percents of every drawn group add up to 100.

## Rules

- The player must be alive, loaded and free, and an NPC with this menu entry must be within 500 units. The request does not name the NPC.
- The coupon must be in the bag, belong to the named group and be in use. A choice must name an item of that group.
- One request uses one coupon. The coupon and the new item are one transaction. The bag stays locked until it is stored, and the player sees nothing before that.
- The new item needs room beside the coupon, even if it is the last one. The client empties the slot of the coupon after the item has arrived.
- For a drawn item there must be room for every possible result. So a full bag never says what the result would have been.
- There is no fee and no daily limit. The client and the tables have neither.

| Group | Result | State |
| --- | --- | --- |
| 1 to 8 | Elixirs, 50 percent each | Works |
| 9 to 12, 14 to 17 | Magic and attribute stones | Works |
| 23 | Enhancers | Works |
| 24 | Avatar dresses | Works |
| 37 | Weapons of degree 9 with +7 (`<O:7>`) | Works |
| 19 to 22, 25 to 28 | Equipment of degree 12 to choose, kind 1 | Works. The coupon texts promise only the item itself, and all 188 rows of kind 1 are equipment without properties. So it comes without a plus and without blue options (local) |
| 39, 40 | Dragon flags with `<M:strv,1,9><M:intv,1,9>` | Works. `strv` is the short name in column 7 of the magic option table, then level and value: options 232 and 233, 9 strength and 9 intelligence. No option has level 9, which settles the order |
| 13, 18, 38 | No items in the table | Refused, as in the client |

## Local choices

| Rule | Value |
| --- | --- |
| Stats of new equipment | The lowest, as for equipment from a merchant |
| Assimilation of new stones | Rolled as for every new stone |
| Error for a wrong request | `183E` |

## Coupon persistence check

Both placing equipment and filling a stack first change a preview of the bag. The exchange records the final destination with `put_item_at` so checkout checks the original destination and writes the reward in the same transaction as the coupon. A gain message alone cannot save the reward.

In official 1.696 on a disposable server, choose **Exchange items** at Gori. Exchange one Weapon Elixir Coupon (item 39576), then use **Exchange All** on the remaining two. Starting with two of each possible reward, the two stacks should total seven. The split varies with the draw. Exchange a 9th Grade Weapon Coupon for Sinnok’s Bow. Reconnect and verify both stacks, the +7 bow, the spent coupons and unchanged gold.

The local PostgreSQL check also forced the coupon update to fail. Neither stack changed and all three coupons remained. After removing the fault, closing and reopening the window allowed a successful retry.

## Another kind of weapon or armour

At Gori a player can turn a weapon or armour piece into another kind of the same series, for example a sword into a bow. Window `109` (`NIFEquipTranslationWnd`) opens by itself from NPC menu bit `33` (hexadecimal, `00D1B5A5`, `00E7C640`). The menu of the fortress manager is entry `33`, but another bit, see [fortress war](fortress-war.md#menu-entries).

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `758B` | Request | u32 NPC, u8 slot, u32 wanted item | Read | `00E7C9BE` |
| `B58B` | Reply | `1` and a u8 that the client does not use, or `2` and a u16 error with the texts of `B034` | Read | `00E7D060` |

`B58B` only empties the window. The old item leaves with `B034` kind `0F`, the new one arrives in the same slot with `B034` kind `06`, and the gold has its own update.

### From the client

- The wanted item has the same code with one word replaced (`004E9B2A` to `004EA129`). Degree, rank, part, sex and people stay.

| Row | Kinds |
| --- | --- |
| Chinese weapon | Sword, blade, spear, glaive, bow |
| European weapon | One-handed sword, two-handed sword, axe, dark staff, two-handed staff, crossbow, dagger, harp, cleric rod |
| Armour | Clothes, light, heavy |

- The item lies in the bag, can be traded and is of degree 15 at most. The client does not look at the plus (`00E7BAF0`). Shields and accessories are not taken.
- The fee is 15 percent of the price of the old item, cut off (`00E7B5B0`).

### Owner decision

The new item keeps everything: its plus and advanced elixir, its stats in percent, blue options, sockets with their stones and the durability that was lost. In 1.696 the two items of all 23,202 pairs have the same degree and the same number of sockets and blue options. A blue option goes only if `magicoptionassign.txt` allows it for the old kind and not for the new one. What an official server does with the plus is unknown.

### Still closed

The same window appraises a gemstone (`758A`, item `40082`) for gold. Mode 6 sends the NPC world ID and absolute bag slot without the wanted item used by `758B`. The server refuses with `B58A 02 3E 18` and leaves the stack and gold unchanged. The amount, probabilities and daily limits are unverified. The error is a local choice from the inventory error table.

## Test with the official client

1. Give a test character an elixir coupon (group 1 to 8) and a weapon coupon (group 37). Leave two bag slots free.
2. Talk to Gori and choose "Exchange items.". The window must open.
3. Put in the elixir coupon and confirm. One elixir appears and one coupon is gone.
4. Put in the weapon coupon, choose a weapon and confirm. It must have +7.
5. Fill the bag and try again. The client must say that the bag is full, and the coupon stays.
6. Log in again and compare the bag.
7. Choose the entry for the equipment exchange. Put in a sword with a plus and blue options, and choose a bow. The window names the fee. After the exchange the bow lies in the same slot with the same plus, percentages, blue options and sockets, and the fee is gone.
8. Try a shield and too little gold. Nothing changes.
9. Exchange a worn armour piece from heavy to light. Log in again and compare both items and the gold.


## Magic POP draws

At the machine, choose a target and put a card in the slot. A win produces a red coupon for that target. A loss produces a green coupon for a weighted consolation item. Take either to the Magic POP Guide and exchange it for the prize. This follows the [published play guide](https://silkroad.gamegami.com/guide.php?catid=71). These coupons are separate from Gori's other exchanges.

- In 1.696 the main screen sends `7118` with a world ID, selection number, absolute bag slot and card tier. Look up the selection in column 6 of the matching GachaItemSet and take the awarded item ID from column 3. Normal selection 3847 is Special Roc Insignia (M), item 41742. An item ID can also be the selection number of an entirely different prize. The older screen omits the tier and can play only normal cards. The machine must be nearby and serve that tier. Paying Premium Silk for a normal card does not make it a premium card.
- `GachaNpcMap.txt` selects the four sets in `GachaItemSet.txt`. Normal and premium use different targets and different consolation pools. Each consolation pool must sum to 10,000. Unknown layouts disable draws instead of silently changing the odds.
- Local interpretation of the tables uses the base rate per 10,000, column 16 (one-based) as the minimum player level and the last number of each packed STR/INT expression as the bonus. Alternate rate columns and the original server's equipment variance rolls are unconfirmed. Equipment starts with zero random variance. No server-side parity claim for rates or random stats.
- Play replaces the card in place. The coupon is a single expendable with its set and item ID in the persisted variance field. The server commits the replacement before sending any result. Send `B118` first so the official client can still find its registered card and unlock the window. Then send the card removal and coupon pickup. Gori's exchange still sends the inventory updates before `B119`. Retrying a completed request cannot spend the same card again. For both red and green results (3.3.14.2), the stack count is followed by the prize item ID and award quantity, both little-endian u32. This applies to pickup, storage and login. Only the server knows the draw set. Entry cards have no prize fields.
- `7119` supplies only the nearby exchange NPC's world ID. One valid coupon in bag order becomes the saved prize in the same slot. The server checks coupon color, set and prize membership before committing the change and replying `B119`. No fresh roll occurs at redemption.

For an owner check, play one normal and one premium card. Check that the client plays the result animation, then relog with a coupon, exchange it at Gori and confirm the awarded item survives another login. The ignored `magic_pop_packed` test uses local game data and temporary database tables.
