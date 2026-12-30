# Avatar options

Switch: `avatar-options` under `[game.systems]`, on by default. While it is off, the request is ignored without a reply and blacksmiths do not show the menu entry.

It lets a player give magic options to an avatar item at a blacksmith. It needs no migration.

## Official 1.696 check

At Weapon Trader Balbardo, choose **Grant magic option on avatar item**. The client closes the menu with `704B` before requesting option 30. Without the merchant transition this showed **Invalid object**. The close and request were observed in the same batch. The same merchant can also accept the request within the existing 350 ms handoff when the messages arrive on separate ticks. The NPC must still offer the option and be in range.

After the fix the client opened Att Grant and the inventory. Placing an unmodified Imperial Twelve-Symbol Robe (M) in the window and confirming the first STR entry showed STR +1 on the tooltip. The local database stored one option (ID 246, value 1) and the gold balance stayed unchanged.

The Rust client then loaded STR +1 and added INT +1 through the same service. On reconnect, 1.696 displayed both increases on the same robe. Both grants were tested in the bag, without equipping the item.

## Dress STR in the official 1.711 client

On the local server, a level 40 Chinese male character started with 60 STR, 60 INT and 100,000 gold. At Weapon Trader Balbardo in Constantinople, put the Imperial Twelve-Symbol Robe (M) (item 23293) from the first bag slot into Att.Grant. Select the first **Str 1 Increase** and confirm. The client reported success, the tooltip gained one line and the database stored option 246 with value 1. Gold stayed at 100,000.

Open Inventory, switch from Outfit to Avatar with the clothing button and click the robe followed by the dress cell. Use the character panel to check the effective stats.

| State | Saved slot | STR | Max HP |
| --- | ---: | ---: | ---: |
| Before and after the grant in the bag | 17 | 60 | 1,298 |
| Equipped | 14 | 61 | 1,320 |
| Returned to the first bag slot | 17 | 60 | 1,298 |
| Equipped again | 14 | 61 | 1,320 |
| Reconnected while equipped | 14 | 61 | 1,320 |

After reconnect, the robe appeared at character selection and in the world. The bag was empty. The character panel showed 60 INT and 1,298 max MP throughout. The database retained 60 base STR, 60 base INT and 100,000 gold. The robe kept a single STR option across the moves and reconnect.

On the second equip, the server received bag slot 17 and avatar cell 0 even though the dress cell was clicked. It resolved the robe to cell 1 and stored it in slot 14.

## Messages

"Read" means that the layout was read completely from the client function at the given address. All numbers are little endian. "Text" is a byte string with a u16 length. Slots are raw bag slots, so the first bag slot is 17.

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `B045` | Reply | NPC menu bit `1E` | Read | `00D16A90` |
| `7046`, `B046` | Both | option `1E` opens the window | Read | `00DBF370` |
| `34A9` | Request | u8 slot, text with the code of the option, such as `MATTR_AVATAR_STR` | Read | `00D3E340` |
| `34AA` | Reply | `1`, u8 that is not 0, u8 slot, then the complete item as in `B034`, or `2` and u16 error | Read | `00DF83A0`, item `01062340` |

The client aborts if the second byte of a success is 0. Its meaning is unknown. The server sends 1.

The error texts are category `1E` in `00CD6ED0`: `E006` no room for another option, `E007` failed, `E008` only avatar items, `E00A` wrong option.

## Rules

- The window shows no price, and the client has no text about one. Granting is free.
- `magicoptionassign.txt` says which options fit: 6 for hats, 20 for dresses, 2 for attachments. The value comes from the `magicoption` tables. Each option has one fixed value.
- Options count while the item is worn, see [avatar clothes](avatars.md). They stop when it is taken off and count again after a login.
- An item has room for as many options as its item data says (column 158).
- Refused: an item outside the bag, an item that is no avatar item, an option of another part, no blacksmith in range, a held bag, and a dead, casting, returning, trading or loading player.
- The changed item is stored in one transaction. The player sees it after the commit. If the server does not learn the result of the commit, the player is disconnected and loads the stored state.

## What the options do

The amounts are game data. The meaning comes from the client's own names for them (`PARAM_AVATAR_*` in `textuisystem.txt`). How the server applies them is a local choice.

| Option | Effect |
| --- | --- |
| `STR`, `INT` and their `_2` to `_4` | 1 point each |
| `HP`, `MP` | 150 |
| `HR`, `ER` | 5% of the final attack or parry rate |
| `DRUA`, "Damage" | 5% more damage |
| `DARA`, "Damage Absorption" | 5% added to the absorption, against players and monsters |
| `MDIA` and its `_2` to `_4`, "Ignore Monster Defense" | 1% each, added to what a spirit skill gives. Only against monsters |
| `LUCK` and its `_2` to `_4` | One point each for reinforcement, see [alchemy](../alchemy.md) |
| `HPRG`, "HP Recovery" and `MPRG`, "MP Recovery" | 25% more passive recovery of HP or MP, see [passive recovery](natural-recovery.md#the-avatar-options) |
| `MATTR_STR_AVATAR`, `MATTR_INT_AVATAR` on kind 4 | Their stored amount |

## Local choices

- Each option fits once on an item. The original rule is unknown.
- The request names no NPC. The server accepts it while any blacksmith with the menu entry is in range.
- A blacksmith is a merchant with `_SMITH` in its code name. This rule existed before.

## Not built

- Adding options to attachments of kind 4 (`avatar_extra`) at a blacksmith. They get STR and INT from Magic POP, and those count while worn.
- Removing an option. The client window has no such action.

## Unknown

- The code in the request is inferred to be the code name of the option (`00B331E0`). If the client sends another name, the reply is `E00A`.

## Test with the official client

1. Give a test character a hat, a dress and an attachment. Talk to a blacksmith and open the entry for avatar options.
2. Add an option to the dress. The tooltip should show it at once, and the gold should not change.
3. Try the same option again, and add options until the item is full. Check the texts.
4. Put a weapon into the window. The client or the server should refuse it.
5. Log out and return. The options must be the same.
6. For HP and MP recovery follow the check in [passive recovery](natural-recovery.md#official-client-check).
