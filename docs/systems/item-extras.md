# Item and skill extras

Switch: `item-extras` under `[game.systems]`, on by default. While it is off, the requests on this page are ignored without a reply.

It lets a player take back skill ranks and mastery levels with a skill restoration potion. It has not been tested with the official client or against a database yet. The other requests on this page are described but not handled.

## Messages

"Read" means that the layout was read completely from the client function at the given address. All numbers are little endian.

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `7202` | Request | u32 potion item, u32 skill (the rank known now), u8 rank to keep | Read | `00D481D0` |
| `B202` | Reply | `1` and u32 skill, or `2` and u16 error. The rank known now means "forgotten", any other ID is the rank that remains | Read | `00DCBAC0` |
| `7203` | Request | u32 potion item, u32 mastery, u8 level to keep | Read | `00D42DE0` |
| `B203` | Reply | `1`, u32 mastery, u8 level, or `2` and u16 error. The client aborts if it does not have the mastery | Read | `00DCB890` |

The error texts are in `00CDDF20`: `7801` not learned, `7802` invalid level, `7803` unknown, `7804` not enough gold, `7805` not enough potions, `7806` needed by another skill.

## Rules

- The player uses item `3828`, `24440` or `41619` from the bag. The client opens the window by itself (`00C91760`). No request reaches the server at that moment.
- One potion pays for one rank or one mastery level. The client window shows the same count and a refund of 100 percent.
- A skill gives back the skill points of every removed rank from the game data. A mastery gives back what its removed levels cost. Learning uses the same tables.
- A mastery cannot go below the level that a known skill needs. A skill cannot go below the rank that another known skill needs.
- Refused: a rank that is not the current one, a level that is not lower, a dead, casting, returning or loading player, a locked bag, and a second request while the first is being stored.
- Potions, skill or mastery, and skill points are one transaction. The player sees the result after the commit. While it runs, learning is refused, and saves leave the masteries out and only add skill points that were gained meanwhile, so that a logout cannot store the old values over the new ones. If the server does not learn the result of the commit, the player is disconnected and loads the stored state.

## Local choices

- A skill whose own effect is still running on the player cannot be taken back. The reply is `7803`.
- The potion items `35257` and `43678` have the same type but are not among the items for which the client opens the window. They are refused.

## Not built

| ID | What the client shows | What is missing |
| --- | --- | --- |
| `3204` and the potion `3673` | An empty message opens the same window with a refund of 80 percent and a gold fee from level 73 | What makes the original server send it. The client aborts if the window is open already. The gold formula in the client was read only in part |
| `7580`, `7583`, `3585` | Item lock. `7583` asks for a code by email, `7580` sends u8 slot, u8 slot and the code, `3585` closes the window. `B580` returns the used slot, the seconds and the locked slot | An email step. Without the code, the lock would protect nothing. A lock must also be checked in every path by which an item leaves the bag |
| `34A9` | Grants a magic option to an avatar item: u8 slot, text with the option name | The client has no reply handler for it. How the item changes on the screen is unknown |
| `7160` | u32 and u32 for one entry of a list. `B160` returns two numbers without a visible effect | The purpose |
| `7619` | `14`, `00` and a u32, sent by a click on one kind of icon | The purpose. It probably ends a timed effect. There is no reply handler |
| `758A`, `758B`, `7591` | A u32 and an item slot, in windows `109` and `10A`. The replies are `1` with small values, or an error | What the exchange costs and gives. They do not belong to pets. `758A` and `758B` are sent by `NIFEquipTranslationWnd` (`00E7CB1E`, `00E7C9BE`), a window that converts equipment for gold. `7591` is sent by `NIFItemTranslationWnd` (`00EC5BDE`), an item exchange window with a time limit. Both names come from source paths in the client |

## Test with the official client

1. Give a test character potion `3828`, a skill with several ranks and enough mastery levels.
2. Use the potion. Lower the skill by one rank, then by several. Check the points, the potions and the skill window.
3. Remove a skill completely. Check that its icon is gone and that it cannot be cast.
4. Try to lower a mastery below what a known skill needs. The client should show the text for `7806`.
5. Lower a mastery. Check health, mana and the mastery window.
6. Log out directly after a withdrawal and return. Points, ranks and potions must be the same.
