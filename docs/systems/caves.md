# Caves and dungeons

Switch: `caves` under `[game.systems]`, on by default. With `caves = false` the server loads no dungeon at all. Every gate into one is then closed, and a player whose saved place is in a dungeon starts in the return town. No migration is needed. A restart of the agent is.

Tried with the official client on 30 December: the first level of the Tomb of Qin-Shi. The gate in region 26284 leads in, walking works, two players see each other, and a player who signs out inside comes back at the same place. The other caves are still to try. The layouts were read from its code, and the floors, gates and monsters come from its files.

## Regions

A dungeon is one region with bit 15 set in its number. `dungeon/dungeoninfo.txt` in `Data.pk2` gives the file. Monsters and levels come from `npcpos.txt` and the character data. "Way in" is the lowest level that a player needs for the gates on the way.

| Region | Name | File | Spawn points | Monster levels | Way in | Status |
| --- | --- | --- | ---: | --- | --- | --- |
| 8001 | Donwhang Stone Cave | `dunhwang_cv` | 172 | 61 to 70 | 50 | Open |
| 8007 | Tomb of Qin-Shi, level 1 | `jinsi_floor01` | 137 | 81 to 85 | 70 | Open |
| 8006 | Tomb of Qin-Shi, level 2 | `jinsi_floor02` | 388 | 85 to 90 | 70 | Open. 20 rooms, joined by gates |
| 8005 | Tomb of Qin-Shi, level 3 | `jinsi_floor03` | 643 | 90 to 95 | 70 | Open. One row at 0, 0, 0 is left out |
| 8004 | Tomb of Qin-Shi, level 4 | `jinsi_floor04` | 534 | 95 to 99 | 70 | Open |
| 8003 | Tomb of Qin-Shi, level 5 | `jinsi_floor05` | 5 | 98 to 100 | none | Closed. No link leads there, see [closed places](closed-places.md#levels-5-and-6-of-the-tomb) |
| 8002 | Tomb of Qin-Shi, level 6 | `jinsi_floor06` | 4 | 90 to 100 | none | Closed, it lies behind level 5 |
| 8010 | Egypt temple | `pha_cv` | 73 | 105 to 110 | 105 | Open through two buildings |
| 800A to 800F | Shrines of the temple | `selkis`, `neith`, `anubis`, `isis`, `haro`, `st_seth` | 33 | 105 to 110 | 105 | Open through portals in the temple. See [Egypt temple](egypt-temple.md) |
| 8012 | Flame Mountain | `flame` | 608 | 71 to 89 | 71 | Copies of the [Forgotten World](forgotten-world.md) |
| 8011 | Cave of Discipline | `SIEGE_DUNGEON` | 86 | 60 to 105 | none | Copies that the owner of a fortress opens, see [Cave of Discipline](fortress-war.md#cave-of-discipline) |
| 8009 | Event cave | `event` | 0 | | none | Closed, no gate and no monsters |
| 8017, 8018 | GM room, prison | `gm_event`, `prison` | 0 | | none | Closed, no gate |
| 801A | Vicious Shadows | `boss_dungeon` | 6 stones | | none | Only in copies, see [its page](vicious-shadows.md) |
| 8013 to 8016 | Jupiter | | 1061 | 113 to 120 | | Copies, on servers above level 110, see [the temple](jupiter-temple.md) |
| 8019 | Kalia Hideout | `bagh_mong_boss` | 27 | 123 to 125 | 121 | Copies, on servers above level 120, see [its page](arabia-dungeon.md) |
| 801B, 801C | Secret tomb | | 46 | 150 to 170 | | Closed at level 140 |
| 8008 | | `gngwc` | | | | Switched off in the client's own list |

`configs/cluster/region_bind_assoc.toml` still decides which areas load. The level 140 configuration includes [Jupiter](jupiter.md), [Arabia](arabia.md) and [Sky Temple](sky-temple.md). [Closed places](closed-places.md) lists every gate and world of the client that nobody can enter, with the reason.

## Gates

Two kinds of gate exist.

- **A building.** Outside, two buildings lead into the temple: 26993 in region 22347 (gate 171 to 173) and 26994 in region 21067 (gate 172 to 174). They use the normal travel menu and `705A`. With the Egypt temple enabled, the gate board replaces the zero fallback with the two job counts for copy zero of the temple and its shrines. Players in transit count at their destination. Civilians count for neither union. The server now places both. Their `B045` has two more u16 in front of the menu: traders with hunters, and thieves (`00DC6520`).
- **A zone.** The meshes of the caves mark a surface with a name such as `GATE_DUNGEON_DH_OUT`. `EventZoneData.txt` ties the name to a gate in `TeleportData.txt`, and `TeleportLink.txt` says where it leads. The client has no request for this. The server moves a player who walks into the zone. This rule is **inferred**, not read.

| Gates | From | To | Level |
| --- | --- | --- | --- |
| 11 and 10 | Region 27028, at 1403, 1845. The way out ends in region 27027 | Donwhang cave | 50, the way out is free |
| 55 and 56 | Region 26284, at 960, 1662 | Tomb, level 1 | 70, the way out is free |
| 57 and 59 | Tomb, level 1 | Tomb, level 2 | |
| 58 to 124 | Between the rooms of level 2 | | Some lead one way only |
| 117 and 126 | Tomb, level 2 | Tomb, level 3 | |
| 127 to 130 and 132 to 135 | Tomb, level 3 | Tomb, level 4 | |
| 173 and 174 | Temple | Outside, to 171 and 172 | 105 |

The server checks each use: the player stands in the zone, is alive and has finished loading, the link exists, the level fits and the arrival has a floor. Refusals use `B05A` with the client's own texts: `1C15` level too low, `1C30` riding, `1C10` with a loaded transport, `1C0B` busy. The client shows them for its own request. Whether it also shows one that it did not ask for is not tested. Whoever was refused, or arrives inside a zone, has to leave it before it works.

### Why a building refuses

`B05A` answers 2 and a code. The texts are those of `00CD8030`, all **read**.

| Code | Text of the client | When the server sends it |
| --- | --- | --- |
| 0 | Invalid object | No open way leads there |
| 4 | The object is too far | Too far from the gate |
| `1C07` | Not enough gold | |
| `1C0B` | Busy | Stall, trade, another journey |
| `1C10` | Cannot teleport while utilizing a transport | The link has restriction kind 2 and a transport is out or stored goods wait |
| `1C13` | Cannot use a riverside ferry. Too far from the dock | Too far from a ferry |
| `1C15` | The level is too low | |
| `1C23` | Either, wearing Job suit, missing Key of bloodline, or not met the require level | The gate to the peak of Mount Roc without its key or in a job suit. `1C24` has the same text |
| `1C2E` | Not wearing a job suit | A temple gate without a suit |
| `1C2F` | Has no right to move on | A temple gate with the suit of the other side |

- **Transports.** Kind 2 stands on every gate of a town, a fortress and the temple, and on no ferry, airship or tunnel. The client says "Cannot teleport in the case of having already summoned a transport. (Can use a ferry)". So a ferry takes the transport along. That kind 2 means this rule is **inferred** from the pattern.
- **Job suit.** `ENTER_LIMIT_CONDITION_JOB_CLOTHES_PUT_ON` is on for the temple. The guard at 171 says "Only Merchants/Hunters may enter", the one at 172 "Only Thieves may enter". The way out asks for no suit. With `jobs = false` nobody is asked. Scrolls and guild recalls into the temple do not check the suit. With jobs and the Egypt temple enabled, from 30 occupants onward a gate denies entry with `1C2D` if adding the entrant would put their side over 70 percent.

- **From field to field.** A gate can also lead to another place outside. The server places these too: Mount Roc (160), the two pairs in Egypt (178 with 180, 179 with 181, from level 95 on the way in), and the ones for higher levels, whose menu offers no way below the level.
- **Reply for the Roc gate.** `B045` of building 24303 has two u32 in front of its menu (`00DC6D5C`). The client prints them as "Entering Lv limit :%d ~ %d" (`00D16CE3`). The server sends 80 and its own highest level.
- **Peak of Mount Roc.** The link from gate 160 to 162 is the only one with the kinds 4, 5 and 6: `4 24164`, `5 24164`, `1 80 999`, `6`. Item 24164 is the Key of Bloodline ("Key for the gate of Ruler"). The text of `1C23` (`00CD8548`) names the job suit, the key and the level, so kind 4 is the key and kind 6 forbids the suit (**inferred**). Everybody needs an own key. No text lets a party in with one key, and the way back is free. Kind 5 probably means that the key is used up. Nothing in the client says so, so the server leaves the key in the bag. Players [earn the key](../npc-quests.md#the-key-of-mount-roc) with quests 91, 92 and 96, or buy it for 5,000,000 gold from Revolutionist Wing (41292), who stands in front of the gate.

## Layouts

A field region keeps its short coordinates. All of these bytes are unchanged. A dungeon counts from its middle and has signed values.

| ID | Direction | In a field region | In a dungeon | Evidence |
| --- | --- | --- | --- | --- |
| `7021`, `70C5` | client | u8 1, u16 region, i16 x, i16 y, i16 z | u8 1, u16 region, i32 x, i32 y, i32 z | read, the signs of x and z seen in the field |
| `B021` destination | server | u8 1, u16 region, u16 x, i16 y, u16 z | u8 1, u16 region, i32 x, i32 y, i32 z | read |
| `B021` source | server | u8 1, u16 region, u16 x, f32 y, u16 z | u8 1, u16 region, i32 x, f32 y, i32 z | read |
| Spawn data, moving | server | u8 1, u8 pace, u16 region, three of 2 bytes | u8 1, u8 pace, u16 region, three of i32 | read |

`x` and `z` of the source count tenths of a unit. For the source, the client picks the width by the region that it stands in itself. So the server never sends `B021` from the field to a dungeon or back. A place with f32 values, as in `B023`, is the same everywhere.

## What the server does

- **Floors.** All rooms of a dungeon are loaded with their triangles, walls and one-way ledges. Only the camps of the event cave have such a line. It lets people out. Several floors can lie above each other. A height always belongs to the floor within 50 units.
- **Walking.** Players, monsters and drops stay on their floor. A step without a floor or through a wall stops the walk, and the player gets the server's place with `B023`.
- **Monsters.** They spawn on the floor of their spawn point, see nobody through a wall and find the way around corners. Attacks and skills do not pass walls or floors.
- **Pets.** They find the way around corners like monsters, to their owner, a target or a drop, and stay on their floor. See [how a pet walks in a dungeon](companions.md#how-a-pet-walks-in-a-dungeon).
- **Death.** A dead player can return to the town. The choice to rise on the spot exists only up to level 10, as outside, so in a cave it takes the resurrection skill of another player.
- **Scrolls.** Return scrolls and guild recall work from inside. Reverse scrolls can save a point in an open cave and lead to one. The client's own table has four such places (Donwhang cave, tomb levels 2 to 4). A scroll into a cave needs the level of its gates. The client has a text for exactly that rule.
- **Vehicles.** Horses and transports cannot be called in a dungeon (`1879`). Nobody rides in.
- **Entering the game.** A place in a dungeon counts only if the dungeon loads, a gate leads to it and a floor lies within 50 units. Otherwise the player starts in the return town.
- **Bosses of the tomb.** The eight generals (14825 to 14832, rarity 8) stand on levels 1 to 3. Each returns 30 to 60 minutes after its death, from the spawn data. The timer does not depend on players nearby, and the first one also waits that long after a start of the server. The same list has Apis (32751) in the field, 3 to 6 hours. They are announced like the other uniques, when they appear and when they fall (`has_timer` in `game/unique.rs`). That the original does so is inferred.
- **Quests.** 1206 to 1235 have their targets in the Donwhang cave and are now offered. See [NPC quests](../npc-quests.md).

## Local choices

| Choice | Value | Where |
| --- | --- | --- |
| Distance at which a part of a dungeon wakes up and falls asleep | 2500 and 3500 units | `game/player_activity.rs` |
| Height within which a floor counts | 50 units | `OBJECT_VERTICAL_TOLERANCE` |
| Gap between two doorways that still belong together | 40 units | `DOORWAY_GAP` in `silkroad-navmesh/src/dungeon.rs` |
| Both outer gates send two u16 counts before the menu in `B045`. The client displays them from 30 total occupants (`00D16A90`). | Hunters and traders together, then thieves | `game/egypt_temple/gates.rs` and `game/target.rs` |
| Marker of a hunt in a cave points at the entrance in the field | | `game/quest.rs` |

## Not known or not built

- What opens the gate from level 4 to level 5 of the tomb. The client has the texts "Gate of Sarin Tribe has opened" and "closed", but the condition is not in its files. Levels 5 and 6 stay closed until then.
- Real contents for the [treasure boxes](treasure-boxes.md) on level 2 of the tomb.
- Wall edges with flag 32 in the files. They are treated as open.

## Test with the official client

Start the agent with the default settings. The log line "World navigation loaded" must show `loaded_dungeons` above 0.

1. **Way in.** With a level 50 character walk to the cave entrance in region 27028, around 1403, 1845. The loading screen appears and the character stands in the cave. With level 49 nothing may happen except a message.
2. **Walking.** Walk by mouse and by keys, along walls and around corners. The character must not jump back in the open and must not pass a wall. A second player must see the same walk.
3. **Monsters.** They stand on the floor. Hit one, run around a corner, and check that it follows. Pick up its drop. With a pet out, walk around corners, send it to a drop and an attack pet to a monster behind one. It never crosses a wall, and a second player sees the same walk.
4. **Skills.** Use a skill that jumps or blinks. Attack around a corner, which must fail or make the character walk.
5. **Death.** Die and revive in town. Die again and let another player use the resurrection skill.
6. **Scrolls.** Use a return scroll inside. Save a reverse point inside and use it from a town. Use the reverse scroll to the cave from the list, and to a party member inside. Let the guild master use a recall scroll while you are inside.
7. **Vehicles.** Try to call a horse inside, and to ride in.
8. **Login.** Log out inside and in again. The character stands in the same place. Set the saved `y` of a test character 500 lower and log in: the character starts in town.
9. **Way out.** Walk into the gate next to the arrival.
10. **Quests.** At level 61 take quest 1206 from its soldier in Donwhang and check that kills in the cave count.
11. **Tomb.** With level 70 or more enter at region 26284, around 960, 1662. Walk through the rooms to level 4 and back.
12. **Temple.** With level 105 or more use the two buildings in regions 22347 and 21067.
13. **Open world.** Walk, ride and fight outside. Nothing may differ from before.
