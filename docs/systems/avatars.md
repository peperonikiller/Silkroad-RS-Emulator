# Avatar clothes

Hats, dresses, attachments and other avatar clothes such as flags are worn in the avatar window, next to the [Devil's Spirit](../devil-spirit.md). There is no switch. The migration is `20261230041713_avatar_slots.sql`. See the [official 1.711 dress STR check](avatar-options.md#dress-str-in-the-official-1711-client) for the tested equipment and stats.

## Cells

Read from `00AE9560`. The item data gives the type.

| Cell | Type | Saved in slot |
| --- | --- | --- |
| 0 hat | 3/1/13/1 | 13 |
| 1 dress | 3/1/13/2 | 14 |
| 2 attachment | 3/1/13/3 | 15 |
| 3 other clothes | 3/1/13/4 | 253 |
| 4 Devil's Spirit | 3/1/14/1 | 16 |

All of them are rows of `character_items`, so a change of clothes is stored in one transaction with the bag. Slot 253 exists because the bag starts at 17 and spirits were already in 16. The bag ends at 241 at the latest, because 242 to 252 hold [job equipment](jobs.md#job-equipment), and the client itself knows no bag slot above 119.

## Messages

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `7034` op `24` | Request | u8 raw bag slot, u8 cell | Read | `00881020`, codec `008777D0` |
| `7034` op `23` | Request | u8 cell, u8 raw bag slot | Read | `00884010`, `00881B0B` |
| `B034` op `23`, `24` | Reply | The same two bytes, u16 amount, u8 count, then rows of u8 operation, u8 source, u8 target, u16 amount | Read | `00D9C7A0`, `00DAC660`, rows `00876120` |
| `3038` | To everybody near and the player | u32 unique ID, u8 slot, u32 item, u8 plus. The client ignores the slot of avatar clothes | Read | `00DD79F0` |
| `3039` | The same | u32 unique ID, u8 slot, u32 item | Read | `00DD7F10` |
| `3018`, `3019` | Others | After the equipment: u8 size, u8 count, then u32 item and u8 plus each | Read | `00A10E70` |
| `3013` | Own character | Second item list: u8 cell and the complete item each | Read | `009F6770` |
| `B007` | Character selection | After the equipment: u8 count, then u32 item and u8 each | Read | `00FE26C0` |

- With a right click the client names the first empty cell and not the cell of the item (`00AED4E0`). The server finds the cell itself and puts it into the reply, which the client follows. The spirit must always name cell 4.
- The client exchanges both cells when the target is taken. A piece can therefore be swapped directly with another one of its kind.
- The client accepts more rows only behind operations `00` and `23` (`00D9D448`).

## Rules

- **Read:** an attachment needs a worn dress. The client says so itself (`UIIT_STT_AVATAR_MAIL_ONLY_WEAR`).
- **Inferred:** the dress must have a place for an attachment. The client disables cell 2 from a byte of the dress (`00AEF0C2`). The server takes column 159 of the item data for it, which is 1 for 406 dresses and 0 for 62 dresses and all other clothes.
- **Inferred:** taking the dress off puts the attachment into the bag as well, in the same reply. Without room for both nothing changes.
- **Local choice:** a direct swap to a dress without that place is refused while an attachment is worn, because the reply to operation `24` cannot carry a second move.
- **Inferred:** clothes with country 0 are for Chinese and with country 1 for European characters. Most have 3 and fit both.
- Dead players and players with an open trade, a stall or a change that is not stored yet cannot change clothes.
- Worn clothes are no bag items. They cannot be sold, dropped, traded, stored or given to a pet, and stay on after a death.

| Refusal | Code |
| --- | --- |
| Not avatar clothes, wrong cell, no dress for the attachment | `180E` |
| For the other sex | `1816` |
| For the other race | `182F` |
| Level too low | `1810` |
| No room in the bag | `1807` |
| Empty cell or no bag cell | `03` |
| Dead, busy or trading | `181E` |

Magic options on worn clothes count, see [avatar options](avatar-options.md).

## Going back to an older server

An older build cannot load a character that wears something from cell 3 (slot 253). Before going back, move those rows to a free bag slot.

## Test with the official client

A character with the developer role can make the items with the GM command `makeitem`. Two players stand near each other, one of them a man.

1. Wear hat 23289, dress 23293, attachment 24154 and flag 10144, once with a right click and once by dragging. The other player must see each piece at once. For women the numbers are 23290, 23294, 24155 and 10145.
2. Try attachment 24154 without a dress and with the wing dress 23297. Try 23290 as a man. Each must be refused with a text and nothing may move.
3. Drag hat 23436 onto the worn hat. Take the dress off while the attachment is worn: both must land in the bag.
4. Fill the bag except for one cell and take the dress off again. It must stay on.
5. Log out. Look at the character selection, return, and let the other player walk away and come back. The clothes must be the same everywhere.
6. Add `STR` to the hat at a blacksmith, put it on and compare the character window, also after a reconnect.
