# Pickup pets

Switch: `companions` under `[game.systems]`. Migration: `20261227000003_companions.sql`. Code: `silkroad-agent/src/game/companions/` and `crates/silkroad-protocol/src/companions.rs`.

A player can summon and dismiss a pickup pet, name it, use its bag, send it to collect drops and extend its time. Attack pets, fellow pets and transports with cargo are not built. Riding horses are described in [riding-horses.md](../riding-horses.md).

Nothing here has been tried with the official client yet.

## Messages

"Read" means read from the client's own code.

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| 704C | request | Pet scroll: slot u8, type u32. Time extension adds the slot of the scroll, u8 | Read | 00885220 |
| B04C | reply | Existing reply. A count of 1 keeps the scroll | Read | existing |
| 3040 | update | Kind 0, slot u8, flags u16 `8200`, seconds u32, state u8 (2 summoned, 3 dismissed), then model u32, name, seconds u32 and a job count u8 | Read | 00DC34C0 |
| 30C8 | update | Pet u32, model u32, HP u32, max HP u32, settings u32, name, bag size u8, bag, u32, scroll slot u8 | Read. The late u32 is stored by the client with no use found. We send 0 | 00DD4840, 00AD2FE0 |
| 30C9 | update | Pet u32, kind u8. 1 closes the window. 5 is followed by the new name | Read | 00DD3CD0 |
| 3015 | update | Existing spawn. A pet has name, owner name, owner job u8, owner u32 and an event u8. Event 1 plays the summon effect | Read | spawn codec tests |
| 7116 / B116 | request, reply | Pet u32. Reply 1, or 2 and reason u16 | Read | 00D3CD70, 00DD3C10 |
| 7117 / B117 | request, reply | Pet u32, name. Reply 1, or 2 and reason u16 | Read | 00E587D0, 00DD3C70 |
| 7420 / B420 | request, reply | Pet u32, kind u8, settings u32. Reply 1 and the same fields, or 2 and reason u16 | Read. The bits belong to the client's pickup window. The server stores them and does not interpret them | 00D3D790, 00DD48B0 |
| 7034 / B034 | request, reply | `10` move inside the pet, `12` drop, `1A` pet to bag, `1B` bag to pet. The reply repeats the request | Read | 00DAC660 |
| B034 `11` | update | Pet u32, slot u8, the item with its final count | Read | 00DAC660 |
| B034 `1C` | update | Pet u32, item for the owner. Used for gold | Read | 00DAC660 |
| 70C5 operation 8 | request | Pet u32, 8, drop u32 | Read | 0075D5D0 |
| B0C5 operation 8 | reply | 1, 8, pet u32, drop u32. Or 2, 8, reason u16, pet u32, drop u32 | Read | 00D998C0, 0075C310 |

The client stops on a B0C5 reason that it does not list. The server sends only 1, 3, `1812`, `1813`, `1839` and `18B4`.

The failure form of B0C5 always contains the vehicle ID. The riding code left it out when the reason was zero. That short reply is fixed here.

## Rules

- A scroll gets a random number on its first use. The number is saved in the item's variance column, and the pet and its bag are saved under that number.
- A used scroll cannot be dropped, sold, stored or traded. This also holds while the switch is off. Mail and gift storage only hand out new items. **Every new system that moves items out of a bag must call `companions::is_used_scroll`.**
- A pet carries no quest items and no companion scrolls. This includes exchanging one into the pet's bag.
- A player has one pet in the world. It leaves on logout and returns when the player uses the scroll again. It follows through a teleport and gets a new world ID.
- A pet cannot be hurt, so it cannot die. If its owner dies it stays, but all bag and pickup requests are refused until the owner is alive.
- Moving an item between the bags is one transaction. Both bags are locked until it is stored. A rejected change leaves both as they were. If the answer of the database is lost, both stay locked and the player is disconnected.
- A dropped item appears only after the change is stored, even if the player left in the meantime.
- Pickup follows the same rules as by hand: owner, party share, quest item and room. A party share of the pet's owner goes into the pet. The share of another member goes into that member's own bag. Gold goes to the owner.
- A pet's time starts at the first summon and runs in real time. The pet leaves when it ends. If its bag still holds items it can be summoned again, but only to take them out.
- If the pets of a character cannot be loaded, the character still joins and every used scroll is refused. A scroll is never treated as new because its pet is missing.

## Local choices

| Rule | Value |
| --- | --- |
| Longest time a pet can have | 365 days |
| Name | 1 to 12 ASCII letters and digits |
| Follow distance | Starts at 50 units and stops at 20 |
| Left behind | More than 700 units. The pet appears again beside its owner |
| Pickup | The drop is within 500 units of the pet and the owner. 500 is the client's own search range. The pet gives up after 10 seconds |
| Path | A straight line. Pets do not avoid walls |
| Party share of an item to its owner | Into the pet's bag |

## Not built

| ID | What is missing |
| --- | --- |
| 7421, 7425, 7427, 7547 | These belong to fellow pets. The 30C8 form for that kind (type 9) has not been read, so the pet cannot be shown |
| 725A | Empty request. B25A is 1, or a status and a u16. What it asks for is unknown |
| 70C6 | Crest u32. B0C6 is 1, or a status and a u16. The upload it belongs to is not built |
| 70C7 | NPC u32, 3 u8. B0C7 is 1 and a u8, or 2 and a u16. The service is unknown |
| 70C0 | NPC u32. B0C0 is 1, or 2 and a u16. The service is unknown |
| 715F | Two u32, then a kind u8 with more data. Neither the kinds nor the reply are understood |
| Attack pets | The 30C8 form is read. The 30C9 forms for experience (3) and hunger (4), feeding, revival and pet attacks are not |
| Transports | Cargo operations of 7034 and the trade rules are not built. They depend on [jobs](jobs.md) |

An expired scroll with an empty bag cannot be thrown away. It takes a slot until its time is extended.

The game data contains 69 pickup pet scrolls. Six of them, items 35579 to 35584, name a pet that the character data does not contain. They are refused and kept.

## Test with the official client

1. Apply the migration, turn on `companions` and restart the agent. Give a character a pickup pet scroll, a time extension and some potions.
2. Use the scroll. The pet appears, follows, and its window opens. A second player sees it too.
3. Name the pet. Change the pickup options and close the window. Dismiss, summon again and check both.
4. Move a stack into the pet, split it there, take it back and drop one item from the pet.
5. Kill monsters alone and in a party with item sharing. Check items, gold and a drop that belongs to someone else.
6. Teleport with the pet out. Log out with items in it, log in and summon it.
7. Try to sell, drop, store and trade the used scroll. All must fail.
8. Use the time extension on the scroll while the pet is out and while it is away.
