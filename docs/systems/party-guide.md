# Party location pin and Reverse Return list

Switch: `party-extras`.

## Messages

| ID | Direction | Layout | Evidence | Client |
| --- | --- | --- | --- | --- |
| `7539` | request | u16 region, three f32 | Read from the client | `00F98A96` |
| `B539` | reply | u8 1; or another u8 and a u16 code | Read from the client | `00DC1CB0` |
| `3540` | sent | u8 1, u16 region, three f32 | Read from the client | `00DC1B30` |
| `759F` | request | empty | Read from the client | `00BAAA30`, `00DBFC00` |
| `B59F` | reply | u8 1, u8 count, rows of u32 member ID, u16 region, u32 button | Read from the client | `00DA37F0`, `00F43C40` |

The triage document counts `7539` as part of the fortress war. It is the location pin of the world map (`UIIT_STT_PARTY_MAP_POINTER`).

## Rules

- A member of a formed party sets the pin. The other members see it on the world map and the small map. Nobody else gets it.
- The position must be made of real numbers of a sensible size. It is only shown, never used to move anybody.
- The Reverse Return window lists the other members of the party with the region they are in. The move button is off for a member who is dead, loading, in a dungeon or in a closed region.
- The scroll itself still checks the chosen member when it is used.
- Without a party the list is empty.
- Both cover the own party and not its union. See `party_extras.md`.

## Inferred

- The other members get `3540`, the setter only `B539`. The setter's client already draws its own pin.
- The client looks a listed member up in its party without a check (`0070D190`). The server therefore lists only current members.

## Local choices

- Every member may set the pin, not only the leader. No rule was found in the code that was read.
- Five pins at once, then one every second.

## Unknown

- The failure codes of `B539`. The client reads the code and shows nothing.

## Test with the official client

1. Turn on `party-extras` and restart the agent. Form a party of A and B.
2. A opens the world map, presses the location pin button and clicks the map. B sees the pin on both maps.
3. B leaves the party. The pin disappears for B.
4. Form the party again. A opens the Reverse Return window from the scroll and looks at the list of members. B is listed with the right region name.
5. A presses the move button for B. A arrives at B and one scroll is used.
6. Repeat while B is dead. The button is off.
