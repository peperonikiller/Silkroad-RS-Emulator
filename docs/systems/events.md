# Fortress, arena, dungeons and events

Switch: `events` under `[game.systems]`, on by default. It exists and has no effect. The client's code and data do not describe the rules of any of these systems completely, so none of them is built.

The requests also cannot be sent today. Nearly all start from an NPC menu entry, and the server never sets the menu bits for them. `705D` needs a fortress in the client's list, and the server sends no fortress list. A failure reply would therefore never be used, and none was added. Whoever sets a menu bit must first build the matching reply.

`7539` was counted as a fortress request. It is the party location pin and is built. See [party guide](party-guide.md).

## What was read

| ID | System | Request | Reply | Client |
| --- | --- | --- | --- | --- |
| `705D` | Return to the fortress | u32, inferred to be the fortress | `B05D`: 2, u16 code. Any success value meets an assertion or is unknown | `00D3F980`, `00DEB1C0` |
| `705E` | Fortress management | many subcommands | one reply with many shapes, not read completely | `00D3F1E0`, `00DA3E40` |
| `7604` | Survival arena, join or cancel | three u8 | `B604`: 1, u8, u8 joined (1) or cancelled (2). Joined adds two u8. Kind 3 carries notices. Other results end with a u16 code | `00D2F24F`, `00E0D170` |
| `7605` | Survival arena, ranking | u8, u8, in one case followed by u8, u16, u8 | `B605`: u8 kind, u16 for kinds 2 and 4, u8, u8 result, then rows or a u16 code | `00E318A0`, `00E0DA60` |
| `766A` | Dungeon of Vicious Shadows | u8, sometimes u32 | `B66A`: u8 kind, then many shapes | `00D2F367`, `00866E6D`, `00E05DE0` |
| `7588` | Battlefield of Infinity | u8, u32 NPC | `B588`: u8, u8, and a u16 code if the second is 2 | `00D2EC51`, `00866CB9`, `00E0A760` |
| `74F6` | Prize draw | u32, text | `B4F6`: u32, u8 result | `00D3E950`, `00DFABC0` |
| `7574` | Balloon event | u8 | `B574`: several kinds | `00D3E8A0`, `00DFAF10` |
| `70ED` | Christmas socks | empty | `B0ED`: 1; or 2, u16 code (3 no socks, 4 no room in the bag) | `00D47DA0`, `00DC6290` |

The other requests of this group are in the [identification](request-identification.md): `74B2` capture the flag, `74D3` battle arena, `74DF` and `74E0` the Egypt temple, `751D` leaving a dungeon, `759D` the transformation and `7679` a seasonal event.

## What an owner has to decide or supply

| System | Exists | Missing | Decision or data |
| --- | --- | --- | --- |
| Fortress war | Fortress gates and names in the client data. Guilds and alliances on the server | Ownership, war schedule, structures, guards, taxes, the management reply | War times, who may register, damage rules, taxes and rewards. The owner allows PvP only as free PvP, so a war between guilds needs a new decision |
| Survival arena, battle arena, capture the flag | Texts, windows and the manager NPCs | Groups, waiting list, maps, score and rewards | Times, group size, levels, points, rewards. All are fights between players and need the same decision |
| Dungeon of Vicious Shadows, Battlefield of Infinity | Texts and windows | Instances of a map for one group, waves and bosses, entry counts | Which monsters appear when, time limits, entry limits, rewards. The server also needs separate copies of a map |
| Prize draw | Result texts | The offers and the chance to win | Offers, price of an entry, chances, dates |
| Balloon event | Level texts. The start text names ten minutes in every hour | Chance for each level and the reward table | Chances, points, rewards |
| Christmas socks | The needed item `ITEM_ETC_E041225_RED_SOCKS` | The gifts and how the socks are found | Gift table, drop rate, dates |
| Egypt temple points | Windows and layouts | How points are earned and spent | Point rules and rewards |

## Rules that stay in force

- Fights between players stay blocked everywhere except for free PvP between two willing players outside towns. No system on this page changes `hostile_action_allowed`.
- Schedules, monsters and rewards are not guessed.

## Suggested order

Christmas socks and the balloon event are the smallest. Each needs one NPC menu bit, one reward table and one transaction for bag and item. A dungeon needs map copies first. The fortress war comes last.

## Test with the official client

There is nothing to test. With the switch on or off, the NPC menus must look the same.
