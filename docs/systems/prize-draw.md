# Prize draw

Switch: `prize_draw` under `[game.systems]`, on by default. The draw stays closed until the owner enters dates and offers. It covers `74F6` and also `7679`, which was listed as a separate seasonal event. `7679` asks for the table of offers that the draw window shows.

A player opens the window at Event So-Ok, pays the items of an offer and learns at once whether the prize is won. It needs the migration `20261229000017_event_claims.sql`. It has not been tested with the official client or against a database yet.

## Messages

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `3013` | Push | Bit `40` of the event mask lets the client ask for the table | Read | `00925220`, `0090B360` |
| `7679` | Request | empty. Sent on a click on an NPC while the client has no table | Read | `0087EF60` |
| `B679` | Reply | For each offer `1` and the fields below. Then `2` | Read | `00D95E90`, `008FC8C0` |
| `34FA` | Push | For each offer `1`, u32 offer. Then `2`. Opens the window | Read | `00DFA5A0` |
| `74F6` | Request | u32 offer, text of the button | Read | `00D3E950` |
| `B4F6` | Reply | u32 offer, u8 result: 1 entered, 2 no entries left, 3 not allowed, 7 bag full, 12 won, 13 lost | Read | `00DFABC0` |
| `34FB` | Push | The list of winners. Not sent | Read | `00DFA6B0` |
| `B4F9` | Push | u8 0, the drawing is complete. Not sent | Read | `00DFA4A0` |

An offer is u32 ID, u8 kind (1 result at once, 2 result later), u8 lowest and u8 highest level, u8 race (0 Chinese, 1 European, 3 any), u8 gender (0 female, 1 male, 2 any), three u32 of unknown meaning, u32 prize and u32 amount, and three costs of u32 item and u32 amount. The window `00E80720` never shows the three unknown numbers. The server sends 0 for them.

## Rules

- The conversation at So-Ok uses the client's texts `UIIT_STT_ENTER_FOR_EVENT_NPC_TALK` and `_CHAT`. Then the server sends the table and opens the window.
- An entry checks the distance to So-Ok, the dates, the limit of the day, the level, the costs and the space for the prize before the roll.
- The costs, the prize, the bag space and the count of the day are one transaction. The reply follows after the commit.
- A second click while the first is stored is ignored.

## Configuration

`[game.events.prize-draw]` with a `schedule` and `offers`. Each offer has `id`, `min-level`, `max-level`, `daily-limit`, `costs` and `prize`. The `chance` of the prize is the chance to win. Keep an ID for the same offer, because the count of the day uses it. An example is in `config-templates/agent_server.toml`.

## Local choices

- All offers are open to every race and gender.
- An offer that is unknown or closed is answered with "not allowed". So are missing items.

## Not built

- Offers whose winners are drawn later, with the winner list and the collection of prizes. The client data has no rule for the time of the drawing or for the collection.

## Unknown

- The original offers.
- The meaning of the three hidden numbers of an offer.

## Test with the official client

1. Enter dates that include today and one offer with a chance of 1.0. Restart the agent.
2. Talk to So-Ok and choose the line for the draw. The window must show the prize, the levels and the costs.
3. Enter without the items, then with them. Check the bag. Log out and return.
4. Enter until the limit of the day. The client says that no entries are left.
5. Change the chance to 0.01 and restart. A lost entry takes the items and says so.
