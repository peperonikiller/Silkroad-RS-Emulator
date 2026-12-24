# Target support

Switch: `target-support`. The key "Target support" (`UIIT_STT_ASSIST_TARGET`) selects what the selected player has selected.

| ID | Direction | Layout | Evidence | Client |
| --- | --- | --- | --- | --- |
| `30C4` | request | u32 ID of the selected player | Read from the client | `0086497C` |
| `B045` | reply | the ordinary selection reply | Read from the client | `00DC6520` |

## Rules

- The other player must be a visible player within the distance for selecting. The player who asks must be alive.
- The target must be a living monster. The server then handles the request like an ordinary selection of that monster, with all its checks.
- Pets and transports are never handed over, and asking about one does nothing. A monster that an attack pet fights can be handed over like any other.
- Otherwise nothing happens and nothing is sent.

## Inferred

- `B045` is the reply. The request has no reply of its own. `B045` carries the ID of the object and its handler selects that object without comparing it with an earlier request.

## Local choices

- A selected player is not handed over. The server does not answer an ordinary selection of a player either, so the right reply for that case is not established.

## Test with the official client

1. Turn on `target-support` and restart the agent. Assign a key to "Target support" if there is none.
2. B selects a monster. A selects B and presses the key. A now has the monster selected and can attack it.
3. B selects nothing or a player. The key does nothing.
