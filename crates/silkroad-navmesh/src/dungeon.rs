//! Floors, walls and event zones of dungeons, read from the client's `.dof` files.
//!
//! A dungeon has no terrain. Each room brings a mesh of floor triangles and marks its edges as
//! wall, doorway or passable. Rooms can lie above each other, so every question needs a height.

use crate::collision::{segments_intersect_2d, triangle_height_xz, OBJECT_VERTICAL_TOLERANCE};
use crate::object::load_collision_bms;
use crate::FileLoader;
use log::warn;
use mint::Vector3;
use silkroad_definitions::Region;
use sr_formats::jmxvbms::{JmxBMesh, NavMesh, ObjectLines};
use sr_formats::jmxvbsr::JmxRes;
use sr_formats::jmxvdof::JmxDungeon;
use std::collections::{HashMap, HashSet};
use std::io;
use std::io::ErrorKind;

const DUNGEON_INFO_FILE: &str = "dungeon/dungeoninfo.txt";
const CELL: f32 = 80.0;
/// An inner line stops who comes from its first triangle with bit 2 and from its second one with
/// bit 1 (`010D2040`, see `stride`). So the camps of the event cave let people out and nobody in.
const WALL_FROM_SOURCE: u8 = 2;
const WALL_FROM_DESTINATION: u8 = 1;
const DOORWAY: u8 = 8;
/// Doorways of two rooms lie up to this far apart. The gap gets a floor. Local choice, it matches
/// every doorway in the Qin-Shi Tomb, the Flame Mountain and the Egyptian temple.
const DOORWAY_GAP: f32 = 40.0;
/// An edge or face of an event zone carries the zone's index in its low bits.
const ZONE_EDGE: u8 = 0x40;
const ZONE_FACE: u8 = 0xC0;
/// A segment that begins this close to a wall may leave it, so that nobody sticks to one.
const TOUCHING: f32 = 1e-3;

type Point = Vector3<f32>;

struct Wall {
    from: Point,
    to: Point,
    /// Blocks whoever comes from the left of `from -> to`, and from the right.
    left: bool,
    right: bool,
}

/// A marked area, such as the ground in front of a gate.
pub struct Zone {
    pub name: String,
    faces: Vec<[Point; 3]>,
    /// The closed border of a zone without faces, in any order.
    border: Vec<[Point; 2]>,
}

impl Zone {
    pub fn contains(&self, x: f32, y: f32, z: f32) -> bool {
        let near = |height: f32| (height - y).abs() <= OBJECT_VERTICAL_TOLERANCE;
        if self.faces.iter().any(|[a, b, c]| triangle_height_xz(*a, *b, *c, x, z).is_some_and(near)) {
            return true;
        }
        let crossings = self
            .border
            .iter()
            .filter(|[a, b]| (a.z > z) != (b.z > z) && x < a.x + (z - a.z) / (b.z - a.z) * (b.x - a.x))
            .count();
        crossings % 2 == 1 && self.border.iter().any(|[a, _]| near(a.y))
    }

    /// The middle of the zone.
    pub fn centre(&self) -> (f32, f32, f32) {
        let points: Vec<_> = self.faces.iter().flatten().chain(self.border.iter().flatten()).collect();
        let mean = |pick: fn(&Point) -> f32| points.iter().map(|p| pick(p)).sum::<f32>() / points.len().max(1) as f32;
        (mean(|p| p.x), mean(|p| p.y), mean(|p| p.z))
    }

    /// The event zones of one mesh. `place` turns its points into world points.
    pub(crate) fn all_of(mesh: &NavMesh, place: impl Fn(u16) -> Option<Point>) -> Vec<Zone> {
        let edges = || mesh.outlines.iter().chain(mesh.inlines.iter());
        let zones = mesh.event.iter().enumerate().take(ZONE_EDGE.into()).map(|(index, name)| {
            let faces = mesh.ground.iter().filter(|(.., mark)| *mark == Some(ZONE_FACE | index as u8));
            let border = edges().filter(|line| line.unk == Some(ZONE_EDGE | index as u8));
            Zone {
                name: name.to_string(),
                faces: faces
                    .filter_map(|(face, ..)| Some([place(face.0[0])?, place(face.0[1])?, place(face.0[2])?]))
                    .collect(),
                border: border
                    .filter_map(|line| Some([place(line.vertex_source)?, place(line.vertex_destination)?]))
                    .collect(),
            }
        });
        zones.filter(|zone| !zone.faces.is_empty() || !zone.border.is_empty()).collect()
    }
}

/// `collision::world_to_object_local` is the way back. With
/// this sign all doorways of neighbouring rooms meet, with the other one about half of them do.
pub(crate) fn placed(origin: Point, yaw: f32, point: Point) -> Point {
    let (sin, cos) = yaw.sin_cos();
    Vector3 {
        x: origin.x + point.x * cos - point.z * sin,
        y: origin.y + point.y,
        z: origin.z + point.x * sin + point.z * cos,
    }
}

#[derive(Default)]
struct Cell {
    floors: Vec<u32>,
    walls: Vec<u32>,
}

#[derive(Default)]
pub struct DungeonMesh {
    floors: Vec<[Point; 3]>,
    walls: Vec<Wall>,
    zones: Vec<Zone>,
    cells: HashMap<(i32, i32), Cell>,
}

/// Every grid cell that the box around these points touches.
fn cells_around(points: &[(f32, f32)]) -> impl Iterator<Item = (i32, i32)> {
    let cell = |value: f32| (value / CELL).floor() as i32;
    let low = |pick: fn(&(f32, f32)) -> f32| cell(points.iter().map(pick).fold(f32::INFINITY, f32::min));
    let high = |pick: fn(&(f32, f32)) -> f32| cell(points.iter().map(pick).fold(f32::NEG_INFINITY, f32::max));
    let (from, to) = ((low(|p| p.0), low(|p| p.1)), (high(|p| p.0), high(|p| p.1)));
    (from.0..=to.0).flat_map(move |x| (from.1..=to.1).map(move |z| (x, z)))
}

/// Above 0 when the point lies left of `from -> to`.
fn side(from: Point, to: Point, x: f32, z: f32) -> f32 {
    (to.x - from.x) * (z - from.z) - (to.z - from.z) * (x - from.x)
}

impl DungeonMesh {
    /// The dungeons that the client lists as active, with the path of each floor file. The region
    /// comes from this list, because three files name a wrong one in their header.
    pub fn list(loader: &dyn FileLoader) -> io::Result<Vec<(Region, String)>> {
        let raw = loader.load_file(DUNGEON_INFO_FILE)?;
        let text = encoding_rs::Encoding::for_bom(&raw).map_or(encoding_rs::EUC_KR, |(encoding, _)| encoding).decode(&raw).0;
        let entry = |line: &str| {
            let mut columns = line.split('\t').map(str::trim);
            let active = columns.next()? == "1";
            let index: u16 = columns.next()?.parse().ok().filter(|index| *index < 0x8000)?;
            let path = columns.next()?.trim_matches('"').replace('\\', "/");
            active.then_some((Region::new(0x8000 | index), path))
        };
        Ok(text.lines().filter_map(entry).collect())
    }

    pub fn load(loader: &dyn FileLoader, path: &str) -> io::Result<Self> {
        let invalid = |what: &str| io::Error::new(ErrorKind::InvalidData, format!("Could not parse {what}"));
        let data = loader.load_file(path)?;
        let (_, dungeon) = JmxDungeon::parse(&data).map_err(|_| invalid(path))?;
        let mut meshes: HashMap<String, JmxBMesh> = HashMap::new();
        let mut result = Self::default();
        let mut doorways = Vec::new();
        for (index, room) in dungeon.room_objects.iter().enumerate() {
            let path = room.path.to_string_lossy().replace('\\', "/");
            if !meshes.contains_key(&path) {
                let data = loader.load_file(&path)?;
                let (_, resource) = JmxRes::parse(&data).map_err(|_| invalid(&path))?;
                let mesh = load_collision_bms(&resource, loader).ok_or_else(|| invalid(&path))?;
                meshes.insert(path.clone(), mesh);
            }
            let mesh = meshes[&path].nav_mesh.as_ref().ok_or_else(|| invalid(&path))?;
            result.add_room(mesh, room.position, room.yaw, index, &mut doorways);
        }
        result.join_doorways(&doorways);
        result.index();
        if result.floors.is_empty() {
            return Err(invalid(path));
        }
        Ok(result)
    }

    fn add_room(&mut self, mesh: &NavMesh, origin: Point, yaw: f32, room: usize, doorways: &mut Vec<(usize, Point, Point)>) {
        let place = |vertex: u16| mesh.vertices.get(usize::from(vertex)).map(|vertex| placed(origin, yaw, vertex.0));
        let corners = |[a, b, c]: [u16; 3]| Some([place(a)?, place(b)?, place(c)?]);
        self.floors.extend(mesh.ground.iter().filter_map(|(face, ..)| corners(face.0)));
        for line in mesh.outlines.iter() {
            let (Some(from), Some(to)) = (place(line.vertex_source), place(line.vertex_destination)) else { continue };
            if line.collision_flag & (WALL_FROM_SOURCE | WALL_FROM_DESTINATION) != 0 {
                self.walls.push(Wall { from, to, left: true, right: true });
            } else if line.collision_flag & DOORWAY != 0 {
                doorways.push((room, from, to));
            }
        }
        let inner = |line: &ObjectLines| {
            let (from, to) = (place(line.vertex_source)?, place(line.vertex_destination)?);
            let flags = line.collision_flag & (WALL_FROM_SOURCE | WALL_FROM_DESTINATION);
            if flags == 0 {
                return None;
            }
            let [a, b, c] = corners(mesh.ground.get(usize::from(line.cell_source))?.0.0)?;
            let source_left = side(from, to, (a.x + b.x + c.x) / 3.0, (a.z + b.z + c.z) / 3.0) > 0.0;
            let (source, destination) = (flags & WALL_FROM_SOURCE != 0, flags & WALL_FROM_DESTINATION != 0);
            let (left, right) = if source_left { (source, destination) } else { (destination, source) };
            Some(Wall { from, to, left, right })
        };
        self.walls.extend(mesh.inlines.iter().filter_map(inner));
        self.zones.extend(Zone::all_of(mesh, place));
    }

    /// Lay a floor between doorways that belong together but do not touch.
    fn join_doorways(&mut self, doorways: &[(usize, Point, Point)]) {
        let gap = |a: Point, b: Point| (a.x - b.x).abs().max((a.y - b.y).abs()).max((a.z - b.z).abs());
        let middle = |a: Point, b: Point| Vector3 { x: (a.x + b.x) / 2.0, y: (a.y + b.y) / 2.0, z: (a.z + b.z) / 2.0 };
        let mut joined = HashSet::new();
        for (index, (room, a, b)) in doorways.iter().enumerate() {
            let nearest = doorways
                .iter()
                .enumerate()
                .filter(|(_, (other, ..))| other != room)
                .map(|(other, (_, c, d))| (other, gap(middle(*a, *b), middle(*c, *d))))
                .min_by(|x, y| x.1.total_cmp(&y.1));
            let Some((other, distance)) = nearest.filter(|(_, distance)| *distance <= DOORWAY_GAP) else { continue };
            // Both sides find each other. One floor is enough.
            if distance < 0.01 || !joined.insert((index.min(other), index.max(other))) {
                continue;
            }
            let (_, mut c, mut d) = doorways[other];
            if gap(*a, c) + gap(*b, d) > gap(*a, d) + gap(*b, c) {
                std::mem::swap(&mut c, &mut d);
            }
            self.floors.push([*a, *b, c]);
            self.floors.push([*b, c, d]);
        }
    }

    fn index(&mut self) {
        for (index, floor) in self.floors.iter().enumerate() {
            for cell in cells_around(&floor.map(|p| (p.x, p.z))) {
                self.cells.entry(cell).or_default().floors.push(index as u32);
            }
        }
        for (index, wall) in self.walls.iter().enumerate() {
            for cell in cells_around(&[(wall.from.x, wall.from.z), (wall.to.x, wall.to.z)]) {
                self.cells.entry(cell).or_default().walls.push(index as u32);
            }
        }
    }

    /// The height of every floor at this place.
    pub fn heights(&self, x: f32, z: f32) -> impl Iterator<Item = f32> + '_ {
        let cell = self.cells.get(&((x / CELL).floor() as i32, (z / CELL).floor() as i32));
        cell.into_iter().flat_map(|cell| &cell.floors).filter_map(move |index| {
            let [a, b, c] = self.floors[*index as usize];
            triangle_height_xz(a, b, c, x, z)
        })
    }

    /// The floor nearest to `reference_y`, if one is close enough to stand on. Without a
    /// reference it is the highest floor.
    pub fn height(&self, x: f32, z: f32, reference_y: Option<f32>) -> Option<f32> {
        let Some(y) = reference_y else { return self.heights(x, z).max_by(f32::total_cmp) };
        self.heights(x, z)
            .filter(|height| (height - y).abs() <= OBJECT_VERTICAL_TOLERANCE)
            .min_by(|a, b| (a - y).abs().total_cmp(&(b - y).abs()))
    }

    /// Whether a wall at this height lies between two places.
    pub fn blocked(&self, from: (f32, f32), to: (f32, f32), y: f32) -> bool {
        cells_around(&[from, to]).filter_map(|cell| self.cells.get(&cell)).flat_map(|cell| &cell.walls).any(|index| {
            let wall = &self.walls[*index as usize];
            let origin = side(wall.from, wall.to, from.0, from.1);
            let length = ((wall.to.x - wall.from.x).powi(2) + (wall.to.z - wall.from.z).powi(2)).sqrt();
            let blocks = if origin > 0.0 { wall.left } else { wall.right };
            if !blocks || origin.abs() <= TOUCHING * length {
                return false;
            }
            let (a, b) = ((wall.from.x, wall.from.z), (wall.to.x, wall.to.z));
            segments_intersect_2d(from, to, a, b).is_some_and(|((x, z), _)| {
                let along = if (b.0 - a.0).abs() > (b.1 - a.1).abs() { (x - a.0) / (b.0 - a.0) } else { (z - a.1) / (b.1 - a.1) };
                let height = wall.from.y + (wall.to.y - wall.from.y) * along;
                (height - y).abs() <= OBJECT_VERTICAL_TOLERANCE
            })
        })
    }

    pub fn zones(&self) -> &[Zone] {
        &self.zones
    }

    pub fn floor_count(&self) -> usize {
        self.floors.len()
    }

    /// Load all enabled dungeons. One that cannot be read is left out and stays closed.
    pub(crate) fn load_all(loader: &dyn FileLoader, enabled: impl Fn(Region) -> bool) -> HashMap<Region, DungeonMesh> {
        let list = match Self::list(loader) {
            Ok(list) => list,
            Err(error) => {
                warn!("No dungeon can open, their list is missing: {error}");
                return HashMap::new();
            },
        };
        let load = |(region, path): (Region, String)| match Self::load(loader, &path) {
            Ok(mesh) => Some((region, mesh)),
            Err(error) => {
                warn!("Dungeon {region} stays closed: {error}");
                None
            },
        };
        list.into_iter().filter(|(region, _)| enabled(*region)).filter_map(load).collect()
    }

    /// Flat floors for tests, each given as its low corner, high corner and height.
    pub fn flat(floors: &[([f32; 2], [f32; 2], f32)], walls: &[([f32; 2], [f32; 2], f32)]) -> Self {
        let at = |[x, z]: [f32; 2], y| Vector3 { x, y, z };
        let mut mesh = Self::default();
        for (low, high, y) in floors {
            let corners = [at(*low, *y), at([high[0], low[1]], *y), at(*high, *y), at([low[0], high[1]], *y)];
            mesh.floors.push([corners[0], corners[1], corners[2]]);
            mesh.floors.push([corners[0], corners[2], corners[3]]);
        }
        mesh.walls.extend(walls.iter().map(|(a, b, y)| Wall { from: at(*a, *y), to: at(*b, *y), left: true, right: true }));
        mesh.index();
        mesh
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floors_above_each_other_are_told_apart() {
        let mesh = DungeonMesh::flat(
            &[([-200., -200.], [200., 200.], 0.), ([-200., -200.], [200., 200.], 120.)],
            &[([0., -200.], [0., 200.], 0.)],
        );
        assert_eq!(mesh.height(-10., 5., Some(8.)), Some(0.));
        assert_eq!(mesh.height(-10., 5., Some(100.)), Some(120.));
        assert_eq!(mesh.height(-10., 5., Some(60.)), None);
        assert_eq!(mesh.height(-10., 5., None), Some(120.));
        assert_eq!(mesh.height(300., 5., None), None);
        assert!(mesh.blocked((-10., 0.), (10., 0.), 0.));
        assert!(mesh.blocked((10., 0.), (-10., 0.), 0.));
        assert!(!mesh.blocked((-10., 0.), (10., 0.), 120.), "the wall is one floor below");
        assert!(!mesh.blocked((-10., 0.), (-10., 50.), 0.));
        assert!(!mesh.blocked((0., 0.), (10., 0.), 0.), "whoever stands on a wall can leave");
    }

    #[test]
    fn a_ledge_blocks_one_way_only() {
        let mut mesh = DungeonMesh::flat(&[([-50., -50.], [50., 50.], 0.)], &[([0., -50.], [0., 50.], 0.)]);
        // The left of a wall that points to +z is -x.
        mesh.walls[0].left = false;
        assert!(!mesh.blocked((-10., 0.), (10., 0.), 0.));
        assert!(mesh.blocked((10., 0.), (-10., 0.), 0.));
    }

    #[test]
    fn a_zone_is_a_closed_border_or_a_set_of_faces() {
        let at = |x, z| Vector3 { x, y: 0., z };
        let (a, b, c, d) = (at(0., 0.), at(10., 0.), at(10., 10.), at(0., 10.));
        let border = Zone { name: "a".into(), faces: vec![], border: vec![[c, d], [a, b], [d, a], [b, c]] };
        let faces = Zone { name: "b".into(), faces: vec![[a, b, c], [a, c, d]], border: vec![] };
        for zone in [border, faces] {
            assert!(zone.contains(5., 0., 6.) && zone.contains(1., 40., 9.));
            assert!(!zone.contains(5., 120., 6.) && !zone.contains(11., 0., 6.) && !zone.contains(5., 0., -1.));
            assert!((zone.centre().0 - 5.).abs() < 2. && zone.centre().1 == 0.);
        }
    }

    #[test]
    fn missing_or_broken_files_close_only_their_dungeon() {
        struct Files;
        impl FileLoader for Files {
            fn load_file(&self, path: &str) -> io::Result<Vec<u8>> {
                match path {
                    DUNGEON_INFO_FILE => Ok(b"1\t1\t\"Dungeon\\a.dof\"\r\n0\t8\t\"Dungeon\\b.dof\"\r\n1\t2\t\"Dungeon\\c.dof\"\r\nx".to_vec()),
                    "Dungeon/a.dof" => Ok(b"broken".to_vec()),
                    _ => Err(ErrorKind::NotFound.into()),
                }
            }
        }
        let list = DungeonMesh::list(&Files).unwrap();
        assert_eq!(list, [(Region::new(0x8001), "Dungeon/a.dof".into()), (Region::new(0x8002), "Dungeon/c.dof".into())]);
        assert!(DungeonMesh::load_all(&Files, |_| true).is_empty());
    }
}
