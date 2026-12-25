# Walls outdoors

No switch. A player on the field stops where the official client stops.

## Why the server has to decide it

`7021` and `7023` carry where a player wants to go, never where they stand. A click above the horizon only carries a direction, so without a wall it never ends. The client stopped at a wall and the server walked on, once from 6542,977 to 6743,1259. For everybody else the player was then somewhere else or out of view, while chat still arrived.

## The rule, read from the client

| Part | Rule | Evidence |
| --- | --- | --- |
| Terrain | An edge between two cells or two regions stops everybody, in both directions, if one of its low two bits is set | `010D8330`, `010D7260`, `010D7270` |
| Onto an object | An outline with bit `10` is not there, one with bit `01` is a wall, any other leads onto the object | `010D2560` |
| On an object | An outline with bit `02` or `10` is a wall, any other leads off it. The terrain below does not count | `010D2040` |
| Inside an object | A line stops who comes from its first triangle with bit `02`, from the second one with bit `01` | `010D24E5`, `010D2508` |

`silkroad_navmesh::stride` holds this rule. The gates of fortresses (`010C9190`) are not part of it.

## What the server does

- Every step of a player outdoors is checked, by direction and to a point, on foot and riding. Pets follow their owner. Monsters keep their own rule.
- At a wall the player stops before it, the goal ends, and `B023` tells the player and everybody in view the exact place. The client may have stopped up to one step further on, so a small correction can be visible.
- On the way the height follows the floor that the player walked onto, as on the client. Otherwise the walls of a bridge and of the ground below it could not be told apart.
- A height within 50 units counts as the same floor. This is a local choice that the older checks already used.

## Checked with the data of the client

- At 6542,977 the client stood next to object 1065. The rule finds that wall 5 to 10 units (half a metre to a metre) away to the east and south, on the same data.
- From every arrival place of 232 gates and towns at least one direction leads 200 units away. Only the small starting rooms of the arenas have one or two.
- One step costs about 7 microseconds in a debug build.
