//! Where the matches take place. Positions are facts of the 1.696 data:
//! the `GATE_ARENA_SCORE_*` rows and the safety zones of the survival arena.
use crate::comp::pos::Position;
use crate::ext::Navmesh;
use cgmath::{Vector2, Vector3};
use silkroad_definitions::Region;
use silkroad_game_base::{Heading, LocalLocation, LocalPosition};

/// Region, x, y and z.
type Spot = (u16, f32, f32, f32);

pub(super) struct Map {
    /// Players on each side.
    pub team_size: usize,
    teams: [&'static [Spot]; 2],
    /// One place for each player of a solo match.
    solo: &'static [Spot],
}

/// By size.
pub(super) static BATTLE: [Map; 3] = [
    Map {
        team_size: 8,
        teams: [&[(29910, 408., 172., 108.)], &[(29910, 1172., 172., 108.)]],
        solo: &[],
    },
    Map {
        team_size: 16,
        teams: [&[(29397, 74., 70., 1660.)], &[(29397, 873., 70., 1660.)]],
        solo: &[],
    },
    Map {
        team_size: 32,
        teams: [&[(29654, 1684., 134., 962.)], &[(29399, 1597., 134., 1044.)]],
        solo: &[],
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
    },
];

impl Map {
    pub(super) fn region(&self) -> Region {
        Region::new(self.teams[0][0].0)
    }

    pub(super) fn solo_size(&self) -> usize {
        self.solo.len()
    }

    pub(super) fn is_loaded(&self, navmesh: &Navmesh) -> bool {
        self.spots().all(|spot| navmesh.mesh_ref_for(Region::new(spot.0)).is_some())
    }

    fn spot(&self, team: Option<usize>, place: usize) -> Spot {
        let spots = team.map_or(self.solo, |team| self.teams[team]);
        spots[place % spots.len()]
    }

    /// Where a player starts. `team` is `None` in a solo match.
    pub(super) fn start(&self, team: Option<usize>, place: usize, navmesh: &Navmesh) -> Position {
        let (region, x, y, z) = self.spot(team, place);
        let region = Region::new(region);
        let ground = LocalLocation(region, Vector2::new(x, z)).to_global();
        let y = navmesh.walkable_height_near(ground, y).unwrap_or(y);
        Position::new(LocalPosition(region, Vector3::new(x, y, z)).to_global(), Heading::from(0u16))
    }

    fn spots(&self) -> impl Iterator<Item = &Spot> {
        self.teams.into_iter().flatten().chain(self.solo)
    }
}

/// All battle maps lie side by side. Low byte x, high byte y, both inclusive.
/// Each box holds the regions of the starts and one region around them. No
/// spawn, NPC, town or gate of the open world lies inside.
const BOXES: [[(u8, u8); 2]; 4] = [
    [(0xd4, 0xd8), (0x71, 0x75)],
    [(0xeb, 0xed), (0x62, 0x64)],
    [(0xef, 0xf2), (0x61, 0x64)],
    [(0xf4, 0xf7), (0x61, 0x64)],
];

fn box_of(region: u16) -> Option<usize> {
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

    #[test]
    fn every_start_lies_in_a_box_of_its_own_arena() {
        for (index, map) in BATTLE.iter().enumerate() {
            assert!(map.spots().all(|spot| box_of(spot.0) == Some(0)), "battle {index}");
        }
        for (index, map) in SURVIVAL.iter().enumerate() {
            assert!(map.spots().all(|spot| box_of(spot.0) == Some(index + 1)), "survival {index}");
            assert_eq!(map.solo_size(), [8, 16, 32][index]);
        }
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
        for map in BATTLE.iter().chain(&SURVIVAL) {
            assert!(map.is_loaded(&navmesh));
            for &(region, x, y, z) in map.spots() {
                let ground = LocalLocation(Region::new(region), Vector2::new(x, z)).to_global();
                let height = navmesh.walkable_height_near(ground, y);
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
}
