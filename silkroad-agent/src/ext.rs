use bevy::prelude::*;
use cgmath::{InnerSpace, MetricSpace, Vector2};
use derive_more::{Deref, DerefMut, From};
use id_pool::IdPool;
use silkroad_agent_persistence::{CharacterPersistence, UserPersistence};
use silkroad_data::npc_pos::NpcPosition;
use silkroad_definitions::Region;
use silkroad_game_base::{GlobalLocation, GlobalPosition, LocalLocation};
use silkroad_navmesh::GlobalNavmesh;
use skrillax_server::Server;
use sqlx::PgPool;
use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Resource, Deref, DerefMut, From)]
pub struct EntityIdPool(IdPool);

impl Default for EntityIdPool {
    fn default() -> Self {
        EntityIdPool(IdPool::new())
    }
}

#[derive(Resource, Deref, DerefMut, From)]
pub struct DbPool(PgPool);

#[derive(Resource, Deref, Clone, From)]
pub struct CharacterPersistenceResource(CharacterPersistence);

#[derive(Resource, Deref, Clone, From)]
pub struct UserPersistenceResource(UserPersistence);

#[derive(Resource, Deref)]
pub struct Navmesh(#[deref] GlobalNavmesh, [Vec<Door>; 2], Vec<Door>);

/// Who closes gates. Each owner replaces only its own.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Gates {
    Fortress,
    FlagGame,
}

impl From<GlobalNavmesh> for Navmesh {
    fn from(mesh: GlobalNavmesh) -> Self {
        Self(mesh, [Vec::new(), Vec::new()], crate::game::fortress::structures::closed_places())
    }
}

/// A closed gate. The ground below it is open in the navmesh, and the client
/// asks the gate itself (00D8A400).
#[derive(Clone, PartialEq)]
pub(crate) struct Door {
    at: GlobalPosition,
    sin: f32,
    cos: f32,
    /// The least x, the greatest x, the least z and the greatest z of the model.
    bounds: [f32; 4],
    /// Nothing of it is farther from its place.
    reach: f32,
}

impl std::fmt::Debug for Door {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Door{:?}", self.bounds)
    }
}

impl Door {
    pub(crate) fn new(at: GlobalPosition, yaw: f32, bounds: [f32; 4]) -> Self {
        let [left, right, back, front] = bounds;
        let reach = left.abs().max(right.abs()).hypot(back.abs().max(front.abs()));
        Self { at, sin: yaw.sin(), cos: yaw.cos(), bounds, reach }
    }

    /// The way back of `silkroad_navmesh::dungeon::placed`.
    fn local(&self, place: GlobalLocation) -> (f32, f32) {
        let far = place.0 - self.at.to_location().0;
        (far.x * self.cos + far.y * self.sin, far.y * self.cos - far.x * self.sin)
    }

    fn holds(&self, place: GlobalLocation) -> bool {
        let (x, z) = self.local(place);
        let [left, right, back, front] = self.bounds;
        (left..=right).contains(&x) && (back..=front).contains(&z)
    }

    /// Whether somebody at this height is on the same floor.
    fn is_near(&self, y: f32) -> bool {
        (y - self.at.0.y).abs() <= silkroad_navmesh::collision::OBJECT_VERTICAL_TOLERANCE
    }

    /// The point of the gate that is closest to this place.
    pub(crate) fn nearest(&self, place: GlobalLocation) -> GlobalLocation {
        let (x, z) = self.local(place);
        let [left, right, back, front] = self.bounds;
        let (x, z) = (x.clamp(left, right), z.clamp(back, front));
        let centre = self.at.to_location().0;
        GlobalLocation(cgmath::Vector2::new(
            centre.x + x * self.cos - z * self.sin,
            centre.y + x * self.sin + z * self.cos,
        ))
    }

    /// Almost every way on the map is far from every gate.
    fn is_far_from(&self, from: GlobalLocation, to: GlobalLocation) -> bool {
        let (way, there) = (to.0 - from.0, self.at.to_location().0 - from.0);
        let length = way.magnitude2();
        let part = if length > 0. { (way.dot(there) / length).clamp(0., 1.) } else { 0. };
        (there - way * part).magnitude2() > self.reach * self.reach
    }

    /// Whoever stands in it can leave, as on the client (00D8A488).
    fn stops(&self, from: &Spot, to: GlobalLocation) -> bool {
        // Closer than half of the thinnest gate.
        const STEP: f32 = 3.;
        if self.is_far_from(from.location, to) {
            return false;
        }
        let way = to.0 - from.location.0;
        let steps = (way.magnitude() / STEP).ceil().max(1.);
        from.y.is_none_or(|y| self.is_near(y))
            && !self.holds(from.location)
            && (1..=steps as u32).any(|step| self.holds(GlobalLocation(from.location.0 + way * (step as f32 / steps))))
    }
}

/// Where a way begins or ends. A dungeon has floors above each other, so there the height counts.
/// In the field it is ignored.
#[derive(Copy, Clone)]
pub struct Spot {
    location: GlobalLocation,
    y: Option<f32>,
}

impl From<GlobalLocation> for Spot {
    fn from(location: GlobalLocation) -> Self {
        Self { location, y: None }
    }
}

impl From<GlobalPosition> for Spot {
    fn from(position: GlobalPosition) -> Self {
        Self { location: position.to_location(), y: Some(position.0.y) }
    }
}

impl From<&crate::comp::pos::Position> for Spot {
    fn from(position: &crate::comp::pos::Position) -> Self {
        position.position().into()
    }
}

/// Sixteen ways to look, all around.
fn directions() -> impl Iterator<Item = f32> {
    (0..16).map(|way| way as f32 * std::f32::consts::TAU / 16.)
}

impl Navmesh {
    /// Replaces all closed gates of this owner.
    pub(crate) fn close(&mut self, owner: Gates, doors: Vec<Door>) {
        self.1[owner as usize] = doors;
    }

    fn doors(&self) -> impl Iterator<Item = &Door> {
        self.1.iter().flatten()
    }

    /// Whether this is a place of a fortress that the client lets nobody onto, whatever stands
    /// there (docs/systems/fortress-war.md). Most of them have ways below or above.
    pub(crate) fn is_closed_place(&self, position: GlobalPosition) -> bool {
        self.2.iter().any(|closed| closed.is_near(position.0.y) && closed.holds(position.to_location()))
    }

    /// The floor of a dungeon next to this height.
    pub fn dungeon_floor(&self, position: GlobalPosition) -> Option<f32> {
        let local = position.to_local();
        self.0.dungeon(local.0)?.height(local.1.x, local.1.z, Some(local.1.y))
    }

    /// The height at `to` for somebody who goes there from `from`.
    pub fn footing(&self, from: GlobalPosition, to: GlobalLocation) -> Option<f32> {
        if !to.region().is_dungeon() {
            return self.height_for(to);
        }
        self.walk(from, to, |_| true).or_else(|| self.dungeon_floor(to.with_y(from.0.y)))
    }

    /// Whether a wall, a gap or another floor lies between two places in a dungeon. The field has
    /// its own rules for each action.
    pub fn separated(&self, from: &crate::comp::pos::Position, to: &crate::comp::pos::Position) -> bool {
        from.location().region().is_dungeon() && !self.clear_segment(from, to, |_| true)
    }

    fn height_for_location(&self, local: LocalLocation) -> Option<f32> {
        self.0
            .resolve_height(local.0, local.1.x, local.1.y, None)
            .or_else(|| {
                self.0
                    .mesh_for(local.0)
                    .and_then(|mesh| mesh.heightmap().height_at_position(local.1.x, local.1.y))
            })
    }

    pub fn walkable_height(&self, location: GlobalLocation) -> Option<f32> {
        let local = location.to_local();
        self.0.resolve_height(local.0, local.1.x, local.1.y, None)
    }

    pub fn walkable_height_near(&self, location: GlobalLocation, reference_y: f32) -> Option<f32> {
        let local = location.to_local();
        self.0
            .resolve_height(local.0, local.1.x, local.1.y, Some(reference_y))
    }

    /// Whether a step ends in a region that has no navmesh. Movement within or
    /// out of such a region stays possible, so nobody who starts there is stuck.
    pub fn leaves_navmesh(&self, from: GlobalLocation, to: GlobalLocation) -> bool {
        enters_unknown_region(from, to, |region| self.0.has_region(region))
    }

    /// Where a short step over the field takes a player on the client.
    pub fn player_stride(&self, from: GlobalPosition, to: GlobalLocation) -> silkroad_navmesh::stride::Stride {
        if self.doors().chain(&self.2).any(|door| door.stops(&from.into(), to)) {
            return silkroad_navmesh::stride::Stride::Blocked;
        }
        let local = from.to_local();
        // A step can end in the next region. The border stands in this mesh too.
        let origin = LocalLocation(local.0, Vector2::new(0.0, 0.0)).to_global();
        self.0.player_stride(local.0, (local.1.x, local.1.y, local.1.z), (to.0.x - origin.0.x, to.0.y - origin.0.y))
    }

    /// The height of the terrain, below every bridge and platform.
    pub fn ground_height(&self, location: GlobalLocation) -> Option<f32> {
        let local = location.to_local();
        self.0.mesh_for(local.0)?.heightmap().height_at_position(local.1.x, local.1.y)
    }

    /// Whether the first `length` units in this direction are free for a player.
    fn free_way(&self, from: GlobalPosition, angle: f32, length: f32) -> bool {
        use silkroad_navmesh::stride::Stride;
        const STEP: f32 = 5.;
        let ahead = Vector2::new(angle.cos(), angle.sin()) * STEP;
        let mut here = from;
        for _ in 0..(length / STEP) as u32 {
            let next = GlobalLocation(here.to_location().0 + ahead);
            let height = match self.player_stride(here, next) {
                Stride::Blocked => return false,
                Stride::Object(height) => Some(height),
                Stride::Ground => self.ground_height(next),
                Stride::Unknown => self.height_for(next),
            };
            here = next.with_y(height.unwrap_or(here.0.y));
        }
        true
    }

    /// Whether a player outdoors stands where the client lets nobody out: inside a wall that
    /// is closed all around, or without a single step to go.
    /// A corner with a metre of room is no trap.
    pub fn trapped(&self, position: GlobalPosition) -> bool {
        let local = position.to_local();
        if local.0.is_dungeon() || !self.0.has_region(local.0) {
            return false;
        }
        self.0.sealed(local.0, (local.1.x, local.1.y, local.1.z))
            || !directions().any(|angle| self.free_way(position, angle, 10.))
    }

    /// Open ground near a trapped player. The client draws its own character in a new place only
    /// if that is more than 50 units away (00D8A1B0), so nothing closer helps.
    pub fn nearest_way_out(
        &self, from: GlobalPosition, allowed: impl Fn(GlobalLocation) -> bool,
    ) -> Option<GlobalPosition> {
        (4..=20).flat_map(|ring| directions().map(move |angle| (ring as f32 * 20., angle))).find_map(|(far, angle)| {
            let place = GlobalLocation(from.to_location().0 + Vector2::new(angle.cos(), angle.sin()) * far);
            if place.region().is_dungeon() || !self.0.has_region(place.region()) || !allowed(place) {
                return None;
            }
            let place = place.with_y(self.height_for(place)?);
            if self.is_closed_place(place) {
                return None;
            }
            let ways = directions().filter(|&angle| self.free_way(place, angle, 200.)).take(4).count();
            (ways == 4 && !self.trapped(place)).then_some(place)
        })
    }

    pub fn clear_segment(
        &self, from: impl Into<Spot>, to: impl Into<Spot>, allowed: impl Fn(GlobalLocation) -> bool,
    ) -> bool {
        let to = to.into();
        let end = self.walk(from, to.location, allowed);
        let there = to.y.filter(|_| to.location.region().is_dungeon());
        end.is_some_and(|end| there.is_none_or(|y| (end - y).abs() <= silkroad_navmesh::collision::OBJECT_VERTICAL_TOLERANCE))
    }

    /// Go straight ahead over open ground. Returns the height at the end.
    pub fn walk(
        &self, from: impl Into<Spot>, to: GlobalLocation, allowed: impl Fn(GlobalLocation) -> bool,
    ) -> Option<f32> {
        let spot = from.into();
        let Spot { location: from, y } = spot;
        let length = from.0.distance(to.0);
        if !length.is_finite() || length > 3840.0 || self.doors().any(|door| door.stops(&spot, to)) {
            return None;
        }
        let segments = (length / 8.0).ceil().max(1.0) as u32;
        let mut prev = from;
        let mut prev_y = match y.filter(|_| from.region().is_dungeon()) {
            Some(y) => self.walkable_height_near(from, y)?,
            None => self.walkable_height(from)?,
        };
        for index in 1..=segments {
            let point = GlobalLocation(from.0 + (to.0 - from.0) * (index as f32 / segments as f32));
            if !allowed(point) {
                return None;
            }
            let next_y = self.walkable_height_near(point, prev_y)?;
            let prev_local = prev.to_local();
            let next_local = point.to_local();
            if prev_local.0 == next_local.0
                && self.0.segment_blocked(
                    prev_local.0,
                    (prev_local.1.x, prev_local.1.y),
                    (next_local.1.x, next_local.1.y),
                    prev_y,
                )
            {
                return None;
            }
            prev = point;
            prev_y = next_y;
        }
        Some(prev_y)
    }

    pub fn next_waypoint(
        &self, from: impl Into<Spot>, to: impl Into<Spot>, allowed: impl Fn(GlobalLocation) -> bool,
    ) -> Option<GlobalLocation> {
        let (from, to) = (from.into(), to.into());
        if self.clear_segment(from, to, &allowed) {
            return Some(to.location);
        }
        if from.location.region().is_dungeon() {
            return self.next_dungeon_waypoint(from, to, allowed);
        }
        let (from, to) = (from.location, to.location);
        // Search the same 20-unit tiles used by the outdoor collision map.
        use std::cmp::Reverse;
        use std::collections::{BinaryHeap, HashMap};
        let cell = |p: GlobalLocation| ((p.0.x / 20.0) as i32, (p.0.y / 20.0) as i32);
        let center = |(x, z): (i32, i32)| GlobalLocation(Vector2::new(x as f32 * 20.0 + 10.0, z as f32 * 20.0 + 10.0));
        let start = cell(from);
        let objective = cell(to);
        let distance = |(x, z): (i32, i32)| x.abs_diff(objective.0) + z.abs_diff(objective.1);
        if distance(start) > 120 {
            return None;
        }
        let mut open = BinaryHeap::from([Reverse((distance(start), 0, start))]);
        let mut visited = HashMap::from([(start, (0, start))]);
        let mut found = None;
        while let Some(Reverse((_, cost, tile))) = open.pop() {
            if visited.len() >= 1024 {
                break;
            }
            if tile == objective && self.clear_segment(center(tile), to, &allowed) {
                found = Some(tile);
                break;
            }
            let origin = if tile == start { from } else { center(tile) };
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let neighbor = (tile.0 + dx, tile.1 + dz);
                let next_cost = cost + 1;
                if visited.get(&neighbor).is_some_and(|(best, _)| *best <= next_cost)
                    || !self.clear_segment(origin, center(neighbor), &allowed)
                {
                    continue;
                }
                visited.insert(neighbor, (next_cost, tile));
                open.push(Reverse((next_cost + distance(neighbor), next_cost, neighbor)));
            }
        }
        let mut tile = found?;
        if tile == start {
            return None;
        }
        while !self.clear_segment(from, center(tile), &allowed) {
            tile = visited.get(&tile)?.1;
            if tile == start {
                return None;
            }
        }
        Some(center(tile))
    }

    /// Job pursuers must use the same connected object floors as a player. In
    /// particular, the terrain under a bridge can be impassable water.
    pub(crate) fn raider_walk(
        &self, from: GlobalPosition, to: GlobalLocation, allowed: impl Fn(GlobalLocation) -> bool,
    ) -> Option<f32> {
        use silkroad_navmesh::stride::Stride;
        if from.region().is_dungeon() {
            return self.walk(from, to, allowed);
        }
        let start = from.to_location().0;
        let distance = start.distance(to.0);
        if !distance.is_finite() || distance > 3840. {
            return None;
        }
        let steps = (distance / 8.).ceil().max(1.) as u32;
        let mut here = from;
        for i in 1..=steps {
            let next = GlobalLocation(start + (to.0 - start) * (i as f32 / steps as f32));
            if !allowed(next) || !self.has_region(next.region()) {
                return None;
            }
            let height = match self.player_stride(here, next) {
                Stride::Blocked | Stride::Unknown => return None,
                Stride::Object(y) => y,
                Stride::Ground => {
                    let local = next.to_local();
                    self.mesh_ref_for(local.0)?.walkable_height(local.1.x, local.1.y)?
                },
            };
            here = next.with_y(height);
        }
        Some(here.0.y)
    }

    pub(crate) fn raider_waypoint(
        &self, from: GlobalPosition, to: GlobalLocation, allowed: impl Fn(GlobalLocation) -> bool,
    ) -> Option<GlobalLocation> {
        if self.raider_walk(from, to, &allowed).is_some() {
            return Some(to);
        }
        Self::layer_waypoint(from.into(), to.into(), |origin, end| {
            self.raider_walk(origin.location.with_y(origin.y?), end.location, &allowed)
        })
    }

    fn next_dungeon_waypoint(&self, from: Spot, to: Spot, allowed: impl Fn(GlobalLocation) -> bool) -> Option<GlobalLocation> {
        Self::layer_waypoint(from, to, |origin, end| {
            let y = self.walk(origin, end.location, &allowed)?;
            end.y.is_none_or(|target| (y - target).abs() <= silkroad_navmesh::collision::OBJECT_VERTICAL_TOLERANCE)
                .then_some(y)
        })
    }

    /// Like `walk`, but a leg that grazes the end of a wall does not count. The client gets the
    /// ends of a leg in rounded units and could stop there.
    pub(crate) fn roomy_walk(
        &self, from: GlobalPosition, to: GlobalLocation, allowed: impl Fn(GlobalLocation) -> bool,
    ) -> Option<f32> {
        const ROOM: f32 = 2.0;
        let start = from.to_location();
        let y = self.walk(from, to, &allowed)?;
        let way = to.0 - start.0;
        if way.magnitude2() < 1.0 {
            return Some(y);
        }
        let aside = Vector2::new(-way.y, way.x).normalize_to(ROOM);
        // Something pokes in between if both ends have room, but not the way.
        let grazes = [aside, -aside].into_iter().any(|aside| {
            let (a, b) = (GlobalLocation(start.0 + aside), GlobalLocation(to.0 + aside));
            self.walk(to.with_y(y), b, &allowed).is_some()
                && self.walk(from, a, &allowed).is_some_and(|y| self.walk(a.with_y(y), b, &allowed).is_none())
        });
        (!grazes).then_some(y)
    }

    /// The next leg of a pet in a dungeon. Only that leg needs the room.
    pub(crate) fn pet_waypoint(
        &self, from: GlobalPosition, to: GlobalPosition, allowed: impl Fn(GlobalLocation) -> bool,
    ) -> Option<GlobalLocation> {
        Self::layer_waypoint(from.into(), to.into(), |origin, end| {
            let y = if origin.location.0 == from.to_location().0 {
                self.roomy_walk(from, end.location, &allowed)?
            } else {
                self.walk(origin, end.location, &allowed)?
            };
            end.y.is_none_or(|target| (y - target).abs() <= silkroad_navmesh::collision::OBJECT_VERTICAL_TOLERANCE)
                .then_some(y)
        })
    }

    /// Keep the reached height for each tile so the next step starts on that floor.
    fn layer_waypoint(from: Spot, to: Spot, walk: impl Fn(Spot, Spot) -> Option<f32>) -> Option<GlobalLocation> {
        use std::cmp::Reverse;
        use std::collections::{BinaryHeap, HashMap};
        const TILE: f32 = 20.0;
        // Floors lie more than this apart almost everywhere. A wrong guess only costs a detour.
        const LAYER: f32 = 80.0;
        type Tile = (i32, i32, i32);
        let tile = |place: GlobalLocation, y: f32| -> Tile {
            ((place.0.x / TILE) as i32, (place.0.y / TILE) as i32, (y / LAYER).round() as i32)
        };
        let centre = |(x, z, _): Tile| GlobalLocation(Vector2::new((x as f32 + 0.5) * TILE, (z as f32 + 0.5) * TILE));
        let start = tile(from.location, from.y?);
        let goal = tile(to.location, 0.0);
        let distance = |tile: Tile| tile.0.abs_diff(goal.0) + tile.1.abs_diff(goal.1);
        if distance(start) > 120 {
            return None;
        }
        let mut open = BinaryHeap::from([Reverse((distance(start), 0, start))]);
        let mut visited = HashMap::from([(start, (0, start, from))]);
        let mut found = None;
        while let Some(Reverse((_, cost, current))) = open.pop() {
            if visited.len() >= 1024 {
                break;
            }
            let origin = visited[&current].2;
            if distance(current) == 0 && walk(origin, to).is_some() {
                found = Some(current);
                break;
            }
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let place = centre((current.0 + dx, current.1 + dz, 0));
                let Some(y) = walk(origin, place.into()) else { continue };
                let (neighbor, next_cost) = (tile(place, y), cost + 1);
                if visited.get(&neighbor).is_some_and(|(best, ..)| *best <= next_cost) {
                    continue;
                }
                visited.insert(neighbor, (next_cost, current, place.with_y(y).into()));
                open.push(Reverse((next_cost + distance(neighbor), next_cost, neighbor)));
            }
        }
        let mut current = found?;
        while current != start {
            let (_, previous, spot) = visited[&current];
            if walk(from, spot).is_some() {
                return Some(spot.location);
            }
            current = previous;
        }
        None
    }

    pub fn height_for<T: Into<LocalLocation>>(&self, location: T) -> Option<f32> {
        let local = location.into();
        self.height_for_location(local)
    }
}

fn enters_unknown_region(from: GlobalLocation, to: GlobalLocation, known: impl Fn(Region) -> bool) -> bool {
    let target = to.region();
    // Coordinates below zero or past the last region would saturate into it.
    let inside = |v: f32| (0.0..256.0 * 1920.0).contains(&v);
    !inside(to.0.x) || !inside(to.0.y) || (target != from.region() && !known(target))
}

#[cfg(test)]
impl Navmesh {
    pub(crate) fn doors_for_test(&self) -> usize {
        self.doors().count()
    }

    /// One region of flat, open ground at height 0.
    pub(crate) fn flat_for_test(region: Region) -> Self {
        Self::walled_for_test(region, None)
    }

    /// The same with a wall across the region at this x.
    pub(crate) fn walled_for_test(region: Region, wall: Option<f32>) -> Self {
        struct Files(Region, Option<f32>);
        impl silkroad_navmesh::FileLoader for Files {
            fn load_file(&self, path: &str) -> std::io::Result<Vec<u8>> {
                if path.ends_with(".ifo") {
                    return Ok(b"JMXVOBJI1000\n0".to_vec());
                }
                if path.ends_with(".mfo") {
                    let mut file = b"JMXVMFO 1000".to_vec();
                    file.extend([0; 12 + 8192]);
                    file[24 + usize::from(self.0.id() >> 3)] = 128 >> (self.0.id() % 8);
                    return Ok(file);
                }
                let mut file = b"JMXVNVM 1000".to_vec();
                // No objects, one cell over the whole region, no walls.
                file.extend(0u16.to_le_bytes());
                file.extend([1u32, 0].map(u32::to_le_bytes).concat());
                file.extend([0f32, 0., 1920., 1920.].map(f32::to_le_bytes).concat());
                file.extend([0; 1 + 4]);
                file.extend(u32::from(self.1.is_some()).to_le_bytes());
                if let Some(x) = self.1 {
                    file.extend([x, 0., x, 1920.].map(f32::to_le_bytes).concat());
                    file.extend([3, 0, 0, 0, 0, 0, 0]);
                }
                file.extend([0; 96 * 96 * 8 + 97 * 97 * 4]);
                Ok(file)
            }
        }
        silkroad_navmesh::builder::NavmeshBuilder::build_from(&Files(region, wall)).unwrap().into()
    }
}

#[cfg(test)]
#[test]
fn movement_stops_at_regions_without_a_navmesh() {
    let at = |x: f32, y: f32| GlobalLocation(Vector2::new(x * 1920.0, y * 1920.0));
    let known = |region: Region| region == Region::from_xy(1, 1);
    assert!(!enters_unknown_region(at(1.2, 1.2), at(1.9, 1.9), known));
    assert!(enters_unknown_region(at(1.2, 1.2), at(0.99, 1.2), known));
    assert!(enters_unknown_region(at(1.2, 1.2), at(1.2, 2.01), known));
    assert!(!enters_unknown_region(at(5.2, 5.2), at(5.3, 5.2), known), "can move where it stands");
    assert!(!enters_unknown_region(at(0.9, 1.2), at(1.1, 1.2), known), "can leave");
    let everywhere = |_| true;
    for outside in [at(-0.01, 5.0), at(5.0, -0.01), at(256.0, 5.0), at(5.0, 256.0), at(f32::NAN, 5.0)] {
        assert!(enters_unknown_region(at(0.1, 5.0), outside, everywhere));
    }
}

#[derive(Resource, Deref, DerefMut, From)]
pub struct ServerResource(Server);

#[derive(Resource, Deref, DerefMut, From)]
pub struct NpcPositionList(Vec<NpcPosition>);

impl NpcPositionList {
    pub fn positions_of(&self, ref_id: u32) -> impl Iterator<Item = &NpcPosition> {
        self.0.iter().filter(move |pos| pos.npc_id == ref_id)
    }
}

#[derive(Default, Resource)]
pub struct ActionIdCounter(AtomicU32);

impl ActionIdCounter {
    pub fn next(&self) -> u32 {
        // sro_client.exe treats cast instance ID 0 as "no active cast", so always yield non-zero IDs.
        loop {
            let next = self.0.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
            if next != 0 {
                return next;
            }
        }
    }
}
