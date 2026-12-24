
Switch: `events` under `[game.systems]`, on by default. It exists and has no effect. The client's code and data do not describe the rules of any of these systems completely, so none of them is built.

The requests also cannot be sent today. Nearly all start from an NPC menu entry, and the server never sets the menu bits for them. A failure reply would therefore never be used, and none was added. Whoever sets a menu bit must first build the matching reply.

`7539` was counted as a fortress request. It is the party location pin and is built. See [party guide](party-guide.md). Fortresses have [their own page](fortress-war.md).

The balloon event, the Christmas socks, the prize draw and the Egypt temple have pages of their own: [balloon event](balloon-event.md), [Christmas socks](christmas-socks.md), [prize draw](prize-draw.md) and [Egypt temple](egypt-temple.md).
The arenas have their own pages: [battle arena](battle-arena.md), [survival arena](survival-arena.md) and [capture the flag](capture-the-flag.md).

## What was read

| ID | System | Request | Reply | Client |
| --- | --- | --- | --- | --- |
| `766A` | Dungeon of Vicious Shadows | u8, sometimes u32 | `B66A`: u8 kind, then many shapes | `00D2F367`, `00866E6D`, `00E05DE0` |
| `7588` | Battlefield of Infinity | u8, u32 NPC | `B588`: u8, u8, and a u16 code if the second is 2 | `00D2EC51`, `00866CB9`, `00E0A760` |


## What an owner has to decide or supply

| System | Exists | Missing | Decision or data |
| --- | --- | --- | --- |
| Dungeon of Vicious Shadows, Battlefield of Infinity | Texts and windows | Instances of a map for one group, waves and bosses, entry counts | Which monsters appear when, time limits, entry limits, rewards. The server also needs separate copies of a map |

## Rules that stay in force

- Fights between players stay blocked except for free PvP between two willing players and the contests that the owner approved, both outside towns. No system on this page changes `hostile_action_allowed`.
- Schedules, monsters and rewards are not guessed.

## Suggested order


## Test with the official client

There is nothing to test. With the switch on or off, the NPC menus must look the same.
