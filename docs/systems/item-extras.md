# Item and skill extras

Switch: `item-extras` under `[game.systems]`, on by default. While it is off, the requests on this page are ignored without a reply.

It lets a player take back skill ranks and mastery levels with a skill restoration potion, or with the quest potion at a potion merchant. It has not been tested with the official client or against a database yet. The other requests on this page are described but not handled.

## Messages

"Read" means that the layout was read completely from the client function at the given address. All numbers are little endian.

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `7046` | Request | u32 NPC, option `0A`. The menu entry "Withdrawing Skill" | Read | `00D2B060` case `16` |
| `3204` | Push | Empty. Opens the window for potion `3673`. The client aborts if the window is open already | Read. That it answers option `0A` is inferred: `B046` has no case for that option (`00DBF370`) | `00DCBC30` |
| `7202` | Request | u32 potion item, u32 skill (the rank known now), u8 rank to keep | Read | `00D481D0` |
| `B202` | Reply | `1` and u32 skill, or `2` and u16 error. The rank known now means "forgotten", any other ID is the rank that remains | Read | `00DCBAC0` |
| `7203` | Request | u32 potion item, u32 mastery, u8 level to keep | Read | `00D42DE0` |
| `B203` | Reply | `1`, u32 mastery, u8 level, or `2` and u16 error. The client aborts if it does not have the mastery | Read | `00DCB890` |

The error texts are in `00CDDF20`: `7801` not learned, `7802` invalid level, `7803` unknown, `7804` not enough gold, `7805` not enough potions, `7806` needed by another skill.

## Rules

- The player uses item `3828`, `24440` or `41619` from the bag. The client opens the window by itself (`00C91760`). No request reaches the server at that moment.
- One potion pays for one rank or one mastery level. The client window shows the same count and a refund of 100 percent.
- A skill gives back the skill points of every removed rank from the game data. A mastery gives back what its removed levels cost. Learning uses the same tables.
- Potion merchants show "Withdrawing Skill". With potion `3673` in the bag, `3204` opens the window. Without it, the dialogue is refused.
- Potion `3673` gives back 80 percent. The lost points are the total times 20 divided by 100, rounded down. It works only near a potion merchant.
- From level 73 on, potion `3673` also costs gold. The formula is below.
- A mastery cannot go below the level that a known skill needs. A skill cannot go below the rank that another known skill needs.
- Refused: a rank that is not the current one, a level that is not lower, a dead, casting, returning or loading player, a locked bag, and a second request while the first is being stored.
- Potions, skill or mastery, and skill points are one transaction. The player sees the result after the commit. While it runs, learning is refused, and saves leave the masteries out and only add skill points that were gained meanwhile, so that a logout cannot store the old values over the new ones. If the server does not learn the result of the commit, the player is disconnected and loads the stored state.

## Gold for the quest potion

Read from `00C52A40`. For each removed rank or level the client computes

`G / 0.8 * 80 * (m / 10 + 1) + 0.5`

in 64 bit floating point, drops the part after the point, and adds the results.

- `G` is the second column of `levelgold.txt` for the level of the character (`008FDFD0`, `GetDropGold`).
- For a skill, `m` is the mastery level that the removed rank needs. For a mastery, `m` is the removed level minus 1.
- Example: at level 80, `G` is 305. A rank that needs mastery level 8 costs 54,900 gold.

Without enough gold the reply is `7804`.

## Local choices

- A skill whose own effect is still running on the player cannot be taken back. The reply is `7803`.
- A second click on the menu entry within 2 seconds gets no answer, because a second `3204` would abort the client.
- The potion items `35257` and `43678` have the same type but are not among the items for which the client opens the window. They are refused.

## Not built

| ID | What the client shows | What is missing |
| --- | --- | --- |
| Quest `QSP_ALL_POTION_1` | It gives potion `3673` for ten cursed hearts `3674` from level 20 on | The quest. Until then only an administrator can give the potion |
| `7160` | u32 and u32. When the player confirms a message before opening a stall, the client sends one for each effect in a list, then opens the stall (`00B84580`, `00866070`). So it ends effects that do not go with a stall. `315C` adds to the list (three u32, the first and third are kept), `315E` removes (two u32). `B160` is `1` and two u32, or `2` and u8, and changes nothing on the screen (`00DF94A0`) | Which effects these are and what the numbers name. This server never sends `315C`, so the client never sends `7160` |
| `7619` | `14`, `00` and u32 item, sent by a click on an icon of kind `15`. It ends a look change item for the berserk state. The same three values appear in `30BF`, state `14`: u8 on, u32 item, and u32 seconds left if on (`00DDA3E0`) | The items that start this look. The server does not support them, so nothing can be ended |
| `7680` | Opens a random box or exchanges equipment. u8 kind and u8 slot (`00885220`): kind 1 Silkroad Box, 2 limited equipment box, 3 ruin equipment box, 7 recipe box, 8 avatar box. Kind 5 is another type. Kind 4 is the Equipment Exchange Ticket for equipment of degree 16 or higher, with two slots (`00EC0260`). `B680` is u8 result, u8 kind, then u32 item, or u16 error (`00DCAB70`) | The possible results and their chances. They are not in the client. The boxes come from the Item Mall or events |
| Chat kind 18 | A party line that starts with `^`, see [party_extras.md](party_extras.md) | Who receives it. The writer gets a failure |
| `758A`, `758B`, `7591` | A u32 and an item slot, in windows `109` and `10A`. The replies are `1` with small values, or an error | What the exchange costs and gives. They do not belong to pets. `758A` and `758B` are sent by `NIFEquipTranslationWnd` (`00E7CB1E`, `00E7C9BE`), a window that converts equipment for gold. `7591` is sent by `NIFItemTranslationWnd` (`00EC5BDE`), an item exchange window with a time limit. Both names come from source paths in the client |

## Test with the official client

1. Give a test character potion `3828`, a skill with several ranks and enough mastery levels.
2. Use the potion. Lower the skill by one rank, then by several. Check the points, the potions and the skill window.
3. Remove a skill completely. Check that its icon is gone and that it cannot be cast.
4. Try to lower a mastery below what a known skill needs. The client should show the text for `7806`.
5. Lower a mastery. Check health, mana and the mastery window.
6. Give the character potion `3673` and choose "Withdrawing Skill" at a potion merchant. The window should open and show 80 percent of the points. Compare its gold with the gold that is taken, below and from level 73.
7. Close the window and open it again. Also try the entry without the potion. The client must not abort.
8. Log out directly after a withdrawal and return. Points, ranks and potions must be the same.

See also [avatar-options.md](avatar-options.md) for `34A9` and [item-lock.md](item-lock.md) for `7580`, `7581`, `7583` and `3585`.
