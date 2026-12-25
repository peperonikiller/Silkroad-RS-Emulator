# Walls outdoors

No switch. A player on the field stops where the official client stops.

## Why the server has to decide it

`7021` carries where a player wants to go (`00D87AB0`) and `7023` only the direction they face (`00D89833`), never where they stand. A click above the horizon only carries a direction, so without a wall it never ends. The client stopped at a wall and the server walked on, once from 6542,977 to 6743,1259. For everybody else the player was then somewhere else or out of view, while chat still arrived.

## The rule, read from the client

| Part | Rule | Evidence |
| --- | --- | --- |
| Terrain | An edge between two cells or two regions stops everybody, in both directions, if one of its low two bits is set | `010D8330`, `010D7260`, `010D7270` |
| Onto an object | An outline with bit `10` is not there, one with bit `01` is a wall, any other leads onto the object | `010D2560` |
| On an object | An outline with bit `02` or `10` is a wall, any other leads off it. The terrain below does not count | `010D2040` |
| Inside an object | A line stops who comes from its first triangle with bit `02`, from the second one with bit `01` | `010D24E5`, `010D2508` |

An object is turned by its yaw like the rooms of a cave (`dungeon::placed`). `world_to_object_local` used the other sign, so walls, floors and bridges of turned objects stood mirrored. Of 37058 outlines around the first towns 204 then lay in a cell that does not name their object, with the right sign none of 37110 does.

`silkroad_navmesh::stride` holds this rule. The gates of fortresses (`010C9190`) are not part of it.

## What the server does

- Every step of a player outdoors is checked, by direction and to a point, on foot and riding. Pets follow their owner. Monsters keep their own rule.
- At a wall the player stops before it and the goal ends. The player gets the normal stop (`B021`), and only the others in view get the exact place (`B023`).
- The client takes `B023` for its own character too (`00DCFF90`, `00D8A210`), unless that character is dead. It draws the character in the new place only if it stands more than 50 units (5 m) away (`00D8A1B0`). A smaller difference stays invisible until the next move. It never asks whether the place is free, so a wrong place can put a character inside a wall. That is why the own client gets no `B023` at a wall.
- **Way out:** At the start of each run the server checks whether the player is trapped: inside a wall that is closed all around, or with a wall within 50 units in each of 16 directions. The client lets nobody out there. Then the server puts the player on the nearest open ground, 80 to 400 units away, and tells everybody including the own client. The run itself is dropped. This also frees characters that were saved in such a place.
- Closed ground counts as a wall if its mean width is below 50 units. This is our own limit. The wall of the house in Jangan has 39. The closed waiting rooms of the arenas, where players belong, have 154 or more.
- On the way the height follows the floor that the player walked onto, as on the client. Otherwise the walls of a bridge and of the ground below it could not be told apart.
- A height within 50 units counts as the same floor. This is a local choice that the older checks already used.

## Checked with the data of the client

- Object 1065, a house in Jangan, stopped the client in two places. At 6542,977 and at 6535,983 the server now stops less than a metre away, from three starts for the second place. Before the yaw was right it went on to 6534.3,987.7 there.
- Both testers were stuck at 6534.3,987.7. That is inside the wall, between its two sides. One click now puts a player there 8 m away on open ground.
- In 12660 runs from all arrival places 5828 ended at a wall and three in a place without a way out. Those runs began at two ferries and at the gate from Baghdad to the Arabia dungeon. The way out works for these too. Whether the client stops there as well was not checked.
- From every arrival place of 232 gates and towns at least one direction leads 200 units away. Only the small starting rooms of the arenas have one or two.
- One step costs about 7 microseconds in a debug build.
