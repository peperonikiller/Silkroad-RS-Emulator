# Stat reset and gender scrolls

Two kinds of scroll undo a choice of the player. Both are used with the normal `704C`. Code: `game/remaking.rs`.

## Taking back stat points

Type `3/3/13/13` with parameter 1 equal to 2. Item `24637` is the reward of quest 418, the others are mall and event items. The skill scroll of the same type has parameter 5 and asks with `74F8` (`00887130`), see [skill-recall.md](skill-recall.md).

- The two levels of the item data are the lowest and the highest level at which it works. The item text counts the highest level that the character ever reached.
- A character begins with 20 strength and 20 intelligence, and each level adds one of both. Everything above that becomes free points again. Points that a level gave stay as they are.
- With nothing to take back the scroll is refused and kept.
- Scroll, stats and points are stored in one transaction. The client then receives `B04C`, `303D` and the free points in `304E`.

## Changing the gender of armor

Type `3/3/13/8`, items `9229` and `10546` for armor up to degree 9 (parameter 1).

- The client asks for a piece of armor in the bag and sends its slot as one more byte of `704C` (`008863C1`).
- The piece becomes the item whose code has `_W_` instead of `_M_`, or the reverse. Enhancement, options, stones and durability stay.
- `B04C` is followed by `3040` with flag `0001` and the new item ID (`00DC39B2`).

| Code | When | Client text |
| --- | --- | --- |
| `1882` | The piece is worn | `UIIT_MSG_STRGERR_CANT_MUTATE_EQUIPED_ITEM` |
| `1883` | Its degree is too high | `UIIT_MSG_STRGERR_CANT_MUTATE_SINCE_EQUIP_CLASS_TOO_HIGH` |
| `1884` | It is no armor, or has no version for the other gender | `UIIT_MSG_STRGERR_INVALID_TRANSGENDER_TARGET` |

## Local readings

The starting values and the answer to a scroll with nothing to undo come from this server, not from an official recording. The same goes for the order of `B04C` and `3040`.
