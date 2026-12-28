//! Where the matches take place. Positions are facts of the 1.696 data:
//! the `GATE_ARENA_SCORE_*` rows and the safety zones of the survival arena.
use crate::comp::pos::Position;
use crate::ext::Navmesh;
use cgmath::{Vector2, Vector3};
use silkroad_definitions::Region;
use silkroad_game_base::{Heading, LocalLocation, LocalPosition};

/// Region, x, y and z.
pub(super) type Spot = (u16, f32, f32, f32);

/// What a match about a flag needs. Red first.
#[derive(Clone, Copy)]
pub(super) struct FlagPlaces {
    pub centre: Spot,
    pub poles: [Spot; 2],
    pub doors: Option<[Spot; 2]>,
    /// Where the monsters stand that have the key of each team.
    pub guards: [&'static [Spot]; 2],
}

pub(super) struct Map {
    /// Players on each side.
    pub team_size: usize,
    teams: [&'static [Spot]; 2],
    /// One place for each player of a solo match.
    solo: &'static [Spot],
    pub flag: Option<FlagPlaces>,
}

/// 1.696 GATE_HUNTER_SPAWN and GATE_THIEF_SPAWN.
pub(super) static STYRIA: Map = Map {
    team_size: 100,
    teams: [&[(32242, 1243., -1832., 7.)], &[(31985, 507., -1832., 1902.)]],
    solo: &[],
    flag: None,
};

/// By size.
pub(super) static BATTLE: [Map; 3] = [
    Map {
        team_size: 8,
        teams: [&[(29910, 408., 172., 108.)], &[(29910, 1172., 172., 108.)]],
        solo: &[],
        flag: None,
    },
    Map {
        team_size: 16,
        teams: [&[(29397, 74., 70., 1660.)], &[(29397, 873., 70., 1660.)]],
        solo: &[],
        flag: None,
    },
    Map {
        team_size: 32,
        teams: [&[(29654, 1684., 134., 962.)], &[(29399, 1597., 134., 1044.)]],
        solo: &[],
        flag: None,
    },
];

/// By matching type: colosseum, desert and palace.
pub(super) static SURVIVAL: [Map; 3] = [
    Map {
        team_size: 4,
        teams: [&[(25580, 1460., 0., 959.)], &[(25580, 459., 0., 960.)]],
        solo: &[
            (25580, 960., 0., 1659.),
            (25580, 1452., 0., 1453.),
            (25580, 1660., 0., 959.),
            (25580, 1453., 0., 466.),
            (25580, 960., 0., 259.),
            (25580, 467., 0., 467.),
            (25580, 260., 0., 960.),
            (25580, 466., 0., 1453.),
        ],
        flag: None,
    },
    Map {
        team_size: 8,
        teams: [&[(25585, 350., 595., 777.)], &[(25584, 1008., 595., 445.)]],
        solo: &[
            (25584, 1633., 594., 1261.),
            (25585, 38., 594., 1173.),
            (25585, 278., 594., 935.),
            (25585, 365., 594., 609.),
            (25585, 277., 594., 282.),
            (25585, 38., 594., 44.),
            (25328, 1632., 594., 1876.),
            (25584, 1306., 594., 44.),
            (25584, 1068., 594., 282.),
            (25584, 980., 594., 609.),
            (25584, 1067., 594., 934.),
            (25584, 1307., 594., 1173.),
            (25584, 1480., 503., 765.),
            (25584, 1789., 503., 765.),
            (25584, 1789., 503., 443.),
            (25584, 1479., 503., 442.),
        ],
        flag: None,
    },
    Map {
        team_size: 16,
        teams: [
            &[(25590, 480., 56., 480.), (25334, 480., 56., 1439.)],
            &[(25333, 1441., 56., 1440.), (25589, 1440., 56., 480.)],
        ],
        solo: &[
            (25589, 1040., 56., 880.),
            (25589, 1359., 56., 880.),
            (25589, 1681., 56., 880.),
            (25589, 1681., 56., 560.),
            (25589, 1680., 56., 240.),
            (25589, 1360., 56., 240.),
            (25589, 1041., 56., 240.),
            (25589, 1040., 56., 560.),
            (25590, 240., 56., 880.),
            (25590, 561., 56., 880.),
            (25590, 880., 56., 880.),
            (25590, 880., 56., 560.),
            (25590, 881., 56., 239.),
            (25590, 560., 56., 239.),
            (25590, 240., 56., 240.),
            (25590, 240., 56., 560.),
            (25333, 1040., 56., 1680.),
            (25333, 1360., 56., 1680.),
            (25333, 1680., 56., 1680.),
            (25333, 1680., 56., 1360.),
            (25333, 1680., 56., 1040.),
            (25333, 1360., 56., 1040.),
            (25333, 1041., 56., 1040.),
            (25333, 1041., 56., 1360.),
            (25334, 240., 56., 1680.),
            (25334, 560., 56., 1680.),
            (25334, 881., 56., 1680.),
            (25334, 881., 56., 1360.),
            (25334, 880., 56., 1040.),
            (25334, 561., 56., 1040.),
            (25334, 241., 56., 1040.),
            (25334, 240., 56., 1360.),
        ],
        flag: None,
    },
];

/// Local choices, except the starts: the data has no places for poles, flags
/// and monsters. See docs/systems/battle-arena.md.
pub(super) static FLAG: [Map; 3] = [
    Map {
        team_size: 8,
        teams: [&[(31194, 175., 660., 1486.)], &[(31195, 64., 660., 1486.)]],
        solo: &[],
        flag: Some(FlagPlaces {
            centre: (31194, 1077., 598., 1800.),
            poles: [(31194, 475., 588., 1486.), (31194, 1684., 588., 1486.)],
            doors: None,
            guards: [&[], &[]],
        }),
    },
    Map {
        team_size: 16,
        // The gates say 648, but the floor lies at 560 here.
        teams: [&[(31444, 1405., 565., 388.)], &[(31445, 883., 565., 161.)]],
        solo: &[],
        flag: Some(FlagPlaces {
            centre: (31445, 166., 555., 268.),
            poles: [(31444, 1800., 498., 388.), (31445, 488., 498., 161.)],
            doors: None,
            guards: [&[], &[]],
        }),
    },
    Map {
        team_size: 32,
        teams: [&[(31191, 319., 1228., 1684.)], &[(31448, 42., 1231., 1401.)]],
        solo: &[],
        flag: Some(FlagPlaces {
            centre: (31191, 1813., 1240., 1830.),
            poles: [(31191, 760., 1130., 1684.), (31448, 42., 1130., 960.)],
            doors: None,
            guards: [&[], &[]],
        }),
    },
];

/// "Event Donwhang Stone Cave", the only region of the server group for the
/// event. Its rooms are facts of `event.dof`, the places in them local choices.
pub(super) static CAVE: Map = Map {
    team_size: 8,
    teams: [&[(CAVE_REGION, 2123., 0., 0.)], &[(CAVE_REGION, -203., 0., 0.)]],
    solo: &[],
    flag: Some(FlagPlaces {
        centre: (CAVE_REGION, 959.7, 0., -340.),
        poles: [(CAVE_REGION, 1299.7, 0., 200.), (CAVE_REGION, 619.7, 0., 200.)],
        // Facts: the marked areas `structure_pos_event_gate_red_r0` and `_blue_r0` of the rooms.
        doors: Some([(CAVE_REGION, 1299.9, 0., -102.5), (CAVE_REGION, 619.8, 0., -102.)]),
        guards: [
            &[
                (CAVE_REGION, 1139.7, 0., 60.),
                (CAVE_REGION, 1459.7, 0., 60.),
                (CAVE_REGION, 1139.7, 0., 340.),
                (CAVE_REGION, 1459.7, 0., 340.),
                (CAVE_REGION, 1299.7, 0., 40.),
            ],
            &[
                (CAVE_REGION, 459.7, 0., 60.),
                (CAVE_REGION, 779.7, 0., 60.),
                (CAVE_REGION, 459.7, 0., 340.),
                (CAVE_REGION, 779.7, 0., 340.),
                (CAVE_REGION, 619.7, 0., 40.),
            ],
        ],
    }),
};
const CAVE_REGION: u16 = 0x8009;

/// A place of the data on the floor of the server.
pub(super) fn ground((region, x, y, z): Spot, navmesh: &Navmesh) -> Position {
    let region = Region::new(region);
    let ground = LocalLocation(region, Vector2::new(x, z)).to_global();
    let floor = if region.is_dungeon() {
        navmesh.dungeon_floor(ground.with_y(y))
    } else {
        navmesh.walkable_height_near(ground, y)
    };
    Position::new(LocalPosition(region, Vector3::new(x, floor.unwrap_or(y), z)).to_global(), Heading::from(0u16))
}

impl Map {
    pub(super) fn region(&self) -> Region {
        Region::new(self.teams[0][0].0)
    }

    pub(super) fn solo_size(&self) -> usize {
        self.solo.len()
    }

    pub(super) fn is_loaded(&self, navmesh: &Navmesh) -> bool {
        let loaded = |region: Region| {
            if region.is_dungeon() { navmesh.has_region(region) } else { navmesh.mesh_ref_for(region).is_some() }
        };
        self.spots().all(|spot| loaded(Region::new(spot.0)))
    }

    fn spot(&self, team: Option<usize>, place: usize) -> Spot {
        let spots = team.map_or(self.solo, |team| self.teams[team]);
        spots[place % spots.len()]
    }

    /// Where a player starts. `team` is `None` in a solo match.
    pub(super) fn start(&self, team: Option<usize>, place: usize, navmesh: &Navmesh) -> Position {
        ground(self.spot(team, place), navmesh)
    }

    fn spots(&self) -> impl Iterator<Item = &Spot> {
        let flag = self.flag.iter().flat_map(|places| {
            let more = places.poles.iter().chain(places.doors.iter().flatten());
            more.chain(places.guards.into_iter().flatten()).chain([&places.centre])
        });
        self.teams.into_iter().flatten().chain(self.solo).chain(flag)
    }
}

/// All battle maps lie side by side. Low byte x, high byte y, both inclusive.
/// Each box holds the regions of the starts and one region around them. No
/// spawn, NPC, town or gate of the open world lies inside.
const BOXES: [[(u8, u8); 2]; 6] = [
    [(0xd4, 0xd8), (0x71, 0x75)],
    [(0xeb, 0xed), (0x62, 0x64)],
    [(0xef, 0xf2), (0x61, 0x64)],
    [(0xf4, 0xf7), (0x61, 0x64)],
    [(0xd4, 0xdb), (0x79, 0x7a)],
    [(241, 242), (124, 125)],
];

fn box_of(region: u16) -> Option<usize> {
    if region == CAVE_REGION {
        return Some(BOXES.len());
    }
    let [x, y] = region.to_le_bytes();
    BOXES.iter().position(|[(x0, x1), (y0, y1)]| (*x0..=*x1).contains(&x) && (*y0..=*y1).contains(&y))
}

pub(super) fn same_arena(one: Region, other: Region) -> bool {
    box_of(one.id()).is_some_and(|arena| box_of(other.id()) == Some(arena))
}

/// Whether an arena covers this region. Nobody may stay there without a match.
pub(crate) fn contains(region: Region) -> bool {
    box_of(region.id()).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgmath::InnerSpace;

    #[test]
    fn every_start_lies_in_a_box_of_its_own_arena() {
        for (index, map) in BATTLE.iter().enumerate() {
            assert!(map.spots().all(|spot| box_of(spot.0) == Some(0)), "battle {index}");
        }
        for (index, map) in SURVIVAL.iter().enumerate() {
            assert!(map.spots().all(|spot| box_of(spot.0) == Some(index + 1)), "survival {index}");
            assert_eq!(map.solo_size(), [8, 16, 32][index]);
        }
        for map in &FLAG {
            assert!(map.spots().all(|spot| box_of(spot.0) == Some(4)));
        }
        assert!(STYRIA.spots().all(|spot| box_of(spot.0) == Some(5)));
        assert!(CAVE.spots().all(|spot| box_of(spot.0) == Some(6)));
        for town in [25000, 23687, 26265, 26959, 27500, 23088, 22106] {
            assert!(!contains(Region::new(town)));
        }
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2 with Data.pk2 beside it"]
    fn every_start_stands_on_walkable_ground() {
        let media = std::path::PathBuf::from(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap());
        let data = pk2_sync::sync::readonly::Pk2::open_readonly(media.with_file_name("Data.pk2"), crate::world::BLOWFISH_KEY).unwrap();
        let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&data, contains).unwrap();
        let navmesh = Navmesh::from(mesh);
        for map in BATTLE.iter().chain(&SURVIVAL).chain(&FLAG).chain([&CAVE, &STYRIA]) {
            assert!(map.is_loaded(&navmesh));
            for &(region, x, y, z) in map.spots() {
                let ground = LocalLocation(Region::new(region), Vector2::new(x, z)).to_global();
                let height = if region == CAVE_REGION {
                    navmesh.dungeon_floor(ground.with_y(y))
                } else {
                    navmesh.walkable_height_near(ground, y)
                };
                assert!(height.is_some_and(|height| (height - y).abs() < 30.), "{region} {x} {y} {z}: {height:?}");
            }
        }
    }

    #[test]
    fn no_town_lies_in_an_arena() {
        for region in 0..0x8000 {
            let region = Region::new(region);
            assert!(!(contains(region) && crate::world::monster_data::is_town(region)));
        }
    }

    /// Every place on a grid that a player reaches on foot, with its height.
    fn roam(navmesh: &Navmesh, from: Position) -> std::collections::HashMap<(i32, i32), f32> {
        use silkroad_game_base::{GlobalLocation, GlobalPosition};
        use silkroad_navmesh::stride::Stride;
        const GRID: f32 = 20.;
        let start = from.position();
        let step = |here: GlobalPosition, to: GlobalLocation| -> Option<f32> {
            if to.region().is_dungeon() {
                return navmesh.walk(here, to, |_| true);
            }
            let (mut here, ahead) = (here, (to.0 - here.to_location().0) / 4.);
            for _ in 0..4 {
                let next = GlobalLocation(here.to_location().0 + ahead);
                let height = match navmesh.player_stride(here, next) {
                    Stride::Blocked => return None,
                    Stride::Object(height) => height,
                    Stride::Ground => navmesh.ground_height(next)?,
                    Stride::Unknown => return None,
                };
                here = next.with_y(height);
            }
            Some(here.0.y)
        };
        let mut seen = std::collections::HashMap::from([((0, 0), start.0.y)]);
        let mut open = std::collections::VecDeque::from([(0, 0)]);
        while let Some((x, z)) = open.pop_front() {
            let at = |x: i32, z: i32| GlobalLocation(start.to_location().0 + Vector2::new(x as f32, z as f32) * GRID);
            let here = at(x, z).with_y(seen[&(x, z)]);
            for (dx, dz) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                let next = (x + dx, z + dz);
                if seen.contains_key(&next) || !contains(at(next.0, next.1).region()) {
                    continue;
                }
                if let Some(height) = step(here, at(next.0, next.1)) {
                    seen.insert(next, height);
                    open.push_back(next);
                }
            }
        }
        seen
    }

    /// How far from this place a player has to stop.
    fn gap(seen: &std::collections::HashMap<(i32, i32), f32>, from: Position, spot: Spot, navmesh: &Navmesh) -> f32 {
        let from = from.position().to_location().0;
        let to = ground(spot, navmesh).position();
        let away = |(&(x, z), &y): (&(i32, i32), &f32)| {
            let at = from + Vector2::new(x as f32, z as f32) * 20.;
            Vector3::new(at.x - to.0.x, y - to.0.y, at.y - to.0.z).magnitude()
        };
        seen.iter().map(away).fold(f32::MAX, f32::min)
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2 with Data.pk2 beside it"]
    fn both_teams_walk_to_the_flag_and_to_every_pole() {
        let media = std::path::PathBuf::from(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap());
        let data = pk2_sync::sync::readonly::Pk2::open_readonly(media.with_file_name("Data.pk2"), crate::world::BLOWFISH_KEY).unwrap();
        let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&data, contains).unwrap();
        let mut navmesh = Navmesh::from(mesh);
        const NEAR: f32 = 40.;
        let mut wrong = Vec::new();
        for (index, map) in FLAG.iter().chain([&CAVE]).enumerate() {
            let places = map.flag.unwrap();
            let starts = [0, 1].map(|team| map.start(Some(team), 0, &navmesh));
            let centre = ground(places.centre, &navmesh);
            for team in [0, 1] {
                let seen = roam(&navmesh, starts[team]);
                let targets = places.poles.iter().chain(places.guards[team]).chain([&places.centre]);
                for &spot in targets {
                    let gap = gap(&seen, starts[team], spot, &navmesh);
                    if gap > NEAR {
                        wrong.push((index, team, spot, gap));
                    }
                }
                let camp = gap(&seen, starts[team], map.teams[1 - team][0], &navmesh);
                if camp < NEAR {
                    wrong.push((index, team, map.teams[1 - team][0], camp));
                }
            }
            // The way back with the flag.
            let seen = roam(&navmesh, centre);
            for pole in places.poles {
                let gap = gap(&seen, centre, pole, &navmesh);
                if gap > NEAR {
                    wrong.push((index, 9, pole, gap));
                }
            }
            let Some(doors) = places.doors else { continue };
            navmesh.close(crate::ext::Gates::FlagGame, super::super::field::barriers(&doors, &navmesh));
            for team in [0, 1] {
                let seen = roam(&navmesh, starts[team]);
                for &spot in places.guards[team].iter().chain([&places.poles[team], &doors[team]]) {
                    let gap = gap(&seen, starts[team], spot, &navmesh);
                    if gap > NEAR {
                        wrong.push((index, team + 10, spot, gap));
                    }
                }
                let through = gap(&seen, starts[team], places.centre, &navmesh);
                if through < 200. {
                    wrong.push((index, team + 20, places.centre, through));
                }
            }
        }
        assert!(wrong.is_empty(), "map, who, place, gap: {wrong:?}");
    }
}
