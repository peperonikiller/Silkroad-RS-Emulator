# Walls outdoors

No switch. A player on the field stops where the official client stops.

## Why the server has to decide it

`7021` carries where a player wants to go (`00D87AB0`) and `7023` only the direction they face (`00D89833`), never where they stand. A click above the horizon only carries a direction, so without a wall it never ends. The client stopped at a wall and the server walked on, once from 6542,977 to 6743,1259. For everybody else the player was then somewhere else or out of view, while chat still arrived.

## The rule, read from the client

| Part | Rule | Evidence |
| --- | --- | --- |
| Terrain | An edge between two cells or two regions stops everybody, in both directions, if one of its low two bits is set | `010D8330`, `010D7260`, `010D7270` |
| Onto an object | An outline with bit `10` is not there, one with bit `01` is a wall, any other leads onto the object. There is no limit for the height of the step: the client compares no heights here | `010D2560` |
| On an object | An outline with bit `02` or `10` is a wall, any other leads off it. The terrain below does not count | `010D2040` |
| To the next object | An outline with bit `08` leads onto the object that the entry in the map links it to, and stops where no link is | `010D22D6`, `010D8107` |
| Off an object | A closed tile below stops as well | `010D82BC` |
| Inside an object | A line stops who comes from its first triangle with bit `02`, from the second one with bit `01` | `010D24E5`, `010D2508` |

An object is turned by its yaw like the rooms of a cave (`dungeon::placed`). `world_to_object_local` used the other sign, so walls, floors and bridges of turned objects stood mirrored. Of 37058 outlines around the first towns 204 then lay in a cell that does not name their object, with the right sign none of 37110 does.

Every object in a cell counts. The map has a collision flag for each of them, but the client only copies it (`010ECFCE`) and never reads it. The server skipped objects without this flag, 5217 of 47328 with a nav mesh, among them the platform at the Jangan ferry.

`silkroad_navmesh::stride` holds this rule. Zones that an object marks (`010C9190`) are not part of it: the gates and barricades of fortresses, and the places there that let nobody in, are checked in `Navmesh::player_stride`, see [the fortress war](fortress-war.md). On a few objects marked `event` the client also checks the terrain and the objects below (`010D8895`), the server does not.

## What the server does

- Every step of a player outdoors is checked, by direction and to a point, on foot and riding. Pets follow their owner. Monsters keep their own rule.
- At a wall the player stops before it and the goal ends. The player gets the normal stop (`B021`), and only the others in view get the exact place (`B023`).
- The client takes `B023` for its own character too (`00DCFF90`, `00D8A210`), unless that character is dead. It draws the character in the new place only if it stands more than 50 units (5 m) away (`00D8A1B0`). A smaller difference stays invisible until the next move. It never asks whether the place is free, so a wrong place can put a character inside a wall. That is why the own client gets no `B023` at an ordinary stop.
- **A client in another place:** the client never says where it stands, so the server can only notice it by clicks that lead nowhere. After two clicks to places more than 100 m away, or seven to any place, that all end at the same wall without 1 m of progress, the own client gets one `B023` with the place of the server. For a rider it names the horse. Clicks less than half a second apart count once, clicks on the horizon do not count, a step away starts anew, and there are ten seconds between two of these messages. The server does not move the player, so nobody gets anywhere with it. The others see what they always see. All of these numbers are our own (`agent/lost.rs`): in the play test of 28 December 2026 nearly all clicks went less than 65 m far, and those of the lost client 180 m and more. The log says "A client is told its place".
- A `B021` with a source does not help a lost client: it drops the whole message if a wall lies between its own place and the source (`00DCC870`, `00D8A210`).
- **Way out:** At the start of each run the server checks whether the player is trapped: inside a wall that is closed all around, or with a wall within 10 units in each of 16 directions. The client lets nobody out there. Then the server puts the player on the nearest open ground, 80 to 400 units away, and tells everybody including the own client. The run itself is dropped. This also frees characters that were saved in such a place.
- Closed ground counts as a wall if its mean width is below 50 units. This is our own limit. The wall of the house in Jangan has 39. The closed waiting rooms of the arenas, where players belong, have 154 or more.
- On the way the height follows the floor that the player walked onto, or the terrain, as on the client. Otherwise the walls of a bridge and of the ground below it could not be told apart.
- The client remembers which object a character stands on. The server takes the nearest floor within 50 units of the height it knows, or the terrain if that is nearer. This is a local choice.
- Monsters get the height of these objects too, but their own wall check still skips objects without the collision flag.

## Legs of a run

A click on the horizon gets a `B021` with a point 400 units ahead, and a new one every 240 units. The client takes each one from where it stands: the new point replaces the old one (`00D8AC90`), nothing waits in a row, and each frame goes on towards it (`00D8B780`), over the border of a region too (`010D8330`). It stops when it is there or at a wall. So a client that stands still after the first leg has met a wall.

## Checked with the data of the client

- The hay bale at 24744 420.56,302.28, where somebody seemed to be stuck on 28 December 2026: all four different clicks in the log led into it. Every way on the other side is free.
- 597 runs up to an edge in four regions: from each of them at least three of 16 directions lead on.
- Object 1065, a house in Jangan, stopped the client in two places. At 6542,977 and at 6535,983 the server now stops less than a metre away, from three starts for the second place. Before the yaw was right it went on to 6534.3,987.7 there.
- Both testers were stuck at 6534.3,987.7. That is inside the wall, between its two sides. One click now puts a player there 8 m away on open ground.
- Platform at the Jangan ferry (object 1012): the client stood at the rim at 5037,1132 and, after the steps, at the tower at 5018,1140. The server stops at 5037.7,1132.0 and 5018.4,1140.5.
- **Stairs to the Jangan town wall:** nobody gets up from 6496,954, and that is right. The foot of the stairs of object 702 is an outline with `03` at x 6496.7, a wall from both sides, and so are both flanks. Client and server stop there alike. Who was put at 24744 1500,150,1860 stood about 8 m above the steps, so probably on the terrain below, where the way off is free. That part is a conclusion, not read from the client.
- 12660 runs from all arrival places, 5877 of them up to a wall: nobody ended in a trap.
- From every arrival place of 232 gates and towns at least one direction leads 200 units away. Only the small starting rooms of the arenas have one or two.
- One step costs about 7 microseconds in a debug build.

## Tracing a player

Trace starts moving when the other player is more than 3 metres away. The server aims for a point 2 metres behind them along the line of approach. It keeps the current destination while the new one is less than a metre from it. These are local movement choices shared with the existing follower logic.

At matching speeds, targeting exactly 3 metres behind a moving player could finish each step before the server sent the walking destination (`B021`). The leader would see the follower standing still while their actual position kept changing. Longer steps give both clients a destination to animate. Trace still uses normal collision and follow limits.
