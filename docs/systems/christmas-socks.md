# Christmas socks

Switch: `christmas_socks` under `[game.systems]`, on by default. The event stays closed until the owner enters dates and gifts. While it is closed, So-Ok's menu has no entry for it.

A player gives Event So-Ok one red sock and gets a gift. It needs the migration `20261229000017_event_claims.sql`. It has not been tested with the official client or against a database yet.

## Messages

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `B045` | Reply | NPC menu bit `15` shows the entry | Read | `00D1F5B0`, `00D2B060` |
| `70ED` | Request | empty | Read | `00D47DA0` |
| `B0ED` | Reply | `1`, or `2` and u16: 3 no socks, 4 no room in the bag | Read | `00DC6290` |

## Rules

- The NPC is `NPC_CH_EVENT_KISAENG1`. The client's greeting for this menu names So-Ok (`00D17AD0`). The player must have her selected and stand near her.
- One request takes one `ITEM_ETC_E041225_RED_SOCKS`. The sock, the gift, the bag space and the count of the day are one transaction. The reply follows after the commit.
- Every possible gift must fit before the roll. The last sock of a stack frees its slot for the gift.
- A second click while the first is stored is ignored.

## Configuration

`[game.events.christmas-socks]`: `schedule`, `daily-limit` (5) and `rewards`. An example is in `config-templates/agent_server.toml`. A wrong item code, amount or chance stops the start. If the chances add up to less than 1, the rest takes the sock and gives nothing.

## Local choices

- The client has only two refusals. "No socks" is also the answer when the day's limit is reached, the event is closed or the player is too far away.

## Unknown

- How players find socks. The game data has the item but no drop, shop or quest for it. Until the owner chooses a source, only an administrator can hand them out.
- The original gifts.

## Test with the official client

1. Enter dates that include today and two gifts. Restart the agent.
2. Click So-Ok. The socks entry must be in the menu. Without socks she says so.
3. Give yourself three socks. Exchange one and check the bag. Log out and return.
4. Fill the bag and try again with two socks in the stack. The bag text appears and no sock is gone.
5. Set `last-date` to yesterday and restart. The entry must be gone.
