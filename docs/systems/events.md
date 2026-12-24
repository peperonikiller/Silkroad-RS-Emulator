# Fortress, arena and dungeons

Switch: `events` under `[game.systems]`, on by default. It exists and has no effect. The client's code and data do not describe the rules of any of these systems completely, so none of them is built.

The requests also cannot be sent today. Nearly all start from an NPC menu entry, and the server never sets the menu bits for them. `705D` needs a fortress in the client's list, and the server sends no fortress list. A failure reply would therefore never be used, and none was added. Whoever sets a menu bit must first build the matching reply.

`7539` was counted as a fortress request. It is the party location pin and is built. See [party guide](party-guide.md).

The balloon event, the Christmas socks, the prize draw and the Egypt temple have pages of their own: [balloon event](balloon-event.md), [Christmas socks](christmas-socks.md), [prize draw](prize-draw.md) and [Egypt temple](egypt-temple.md).
The arenas have their own pages: [battle arena](battle-arena.md), [survival arena](survival-arena.md) and [capture the flag](capture-the-flag.md).

## What was read

| ID | System | Request | Reply | Client |
| --- | --- | --- | --- | --- |
| `705D` | Return to the fortress | u32, inferred to be the fortress | `B05D`: 2, u16 code. Any success value meets an assertion or is unknown | `00D3F980`, `00DEB1C0` |
| `705E` | Fortress management | many subcommands | one reply with many shapes, not read completely | `00D3F1E0`, `00DA3E40` |
| `766A` | Dungeon of Vicious Shadows | u8, sometimes u32 | `B66A`: u8 kind, then many shapes | `00D2F367`, `00866E6D`, `00E05DE0` |
| `7588` | Battlefield of Infinity | u8, u32 NPC | `B588`: u8, u8, and a u16 code if the second is 2 | `00D2EC51`, `00866CB9`, `00E0A760` |


## What an owner has to decide or supply

| System | Exists | Missing | Decision or data |
| --- | --- | --- | --- |
| Fortress war | Fortress gates and names in the client data. Guilds and alliances on the server | Ownership, war schedule, structures, guards, taxes, the management reply | War times, who may register, damage rules, taxes and rewards. The owner allows PvP only as free PvP, so a war between guilds needs a new decision |
| Dungeon of Vicious Shadows, Battlefield of Infinity | Texts and windows | Instances of a map for one group, waves and bosses, entry counts | Which monsters appear when, time limits, entry limits, rewards. The server also needs separate copies of a map |

## Rules that stay in force

- Fights between players stay blocked except for free PvP between two willing players and the contests that the owner approved, both outside towns. No system on this page changes `hostile_action_allowed`.
- Schedules, monsters and rewards are not guessed.

## Suggested order

The time table and the reward list of the events (`game/events/schedule.rs` and `rewards.rs`) can serve these systems too. A dungeon needs map copies first. The fortress war comes last.

## Test with the official client

There is nothing to test. With the switch on or off, the NPC menus must look the same.
