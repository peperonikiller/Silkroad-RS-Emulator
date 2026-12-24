# Guild mercenaries

Not built. The request `7259` is ignored without a reply. The switch `mercenaries` has no effect.

The client can improve guild soldiers for gold and guild points. The soldiers themselves come from summon scrolls, which this server cannot use yet. An improvement would take the price and give nothing.

## What is known

| ID | Direction | Layout | Client address |
| --- | --- | --- | --- |
| `7259` | Request | u32 NPC, u8 ability | `00D2CCD5` |
| `B259` | Reply | `1` and u8 ability, or `2` and u16 error | `00DE30A0` |

| Ability | Meaning |
| --- | --- |
| 1 | Defence |
| 2 | Attack |
| 4 | Hit and parry |
| 8 | HP |
| 10h | Resistance |
| 0 | Reset all |

- The guild needs level 4 and can have two abilities. One costs 500,000 gold and 50,000 guild points, a reset 500,000 gold and 100,000 guild points.
- Errors: `4C52` to `4C55`.
- The menu entry is action `23h`. `00D1C7F0` adds it at NPCs of a fortress area with the menu bits `13h` and `14h`, together with other fortress entries that are not built.
- The guild managers have the summon scrolls 9276 to 9281 and 10378 to 10386 in their shop data, for 100,000 gold and 5,000 guild points each. The server does not sell them.

## What is missing

- How a scroll summons soldiers: how many, how long, who commands them and where they may fight. Its first parameter is 20, and whether this is a level or a time is not known.
- How strong each ability is. The client has only the names.
- The NPCs of a fortress area, which belong to the fortress war.
