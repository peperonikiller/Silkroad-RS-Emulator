# Target support

Switch: `target-support` under `[game.systems]`, on by default. The key "Target support" (`UIIT_STT_ASSIST_TARGET`) selects what the selected player has selected.

| ID | Direction | Layout | Evidence | Client |
| --- | --- | --- | --- | --- |
| `30C4` | request | u32 ID of the selected player | Read from the client | `0086497C` |
| `B045` | reply | the ordinary selection reply | Read from the client | `00DC6520` |

## Rules

- The other player must be a visible player within the distance for selecting. The player who asks must be alive.
- The target must be a living monster, or a living player whom the asking player can see. The server then handles the request like an ordinary selection, with all its checks. Attacking a player still needs a fight that allows it.
- If the other player has selected the one who asks, nothing happens.
- Pets and transports are never handed over, and asking about one does nothing. A monster that an attack pet fights can be handed over like any other.
- Otherwise nothing happens and nothing is sent.

## Inferred

- `B045` is the reply. The request has no reply of its own. `B045` carries the ID of the object and its handler selects that object without comparing it with an earlier request.

## Local choices

- A selected player is handed over with the same `B045` that a click on that player gets. Until December 27, 2026 only monsters were.

## Test with the official client

1. Assign a key to "Target support" if there is none.
2. B selects a monster. A selects B and presses the key. A now has the monster selected and can attack it.
3. B selects a third player. A presses the key and has the third player selected.
4. B selects nothing, or A. The key does nothing.

Tried on 30 December: step 2 works with the key J. The other player must be near enough to be selected, about 50 m were too far. Steps 3 and 4 are still to try.
