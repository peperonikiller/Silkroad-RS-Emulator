use bevy::prelude::*;
use cgmath::{MetricSpace, Vector2};
use derive_more::{Deref, DerefMut, From};
use id_pool::IdPool;
use silkroad_agent_persistence::{CharacterPersistence, UserPersistence};
use silkroad_data::npc_pos::NpcPosition;
use silkroad_definitions::Region;
use silkroad_game_base::{GlobalLocation, LocalLocation};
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

#[derive(Resource, Deref, From)]
pub struct Navmesh(GlobalNavmesh);

impl Navmesh {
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
        enters_unknown_region(from, to, |region| self.0.mesh_ref_for(region).is_some())
    }

    pub fn clear_segment(
        &self, from: GlobalLocation, to: GlobalLocation, allowed: impl Fn(GlobalLocation) -> bool,
    ) -> bool {
        let length = from.0.distance(to.0);
        if !length.is_finite() || length > 3840.0 {
            return false;
        }
        let segments = (length / 8.0).ceil().max(1.0) as u32;
        let mut prev = from;
        let mut prev_y = match self.walkable_height(from) {
            Some(y) => y,
            None => return false,
        };
        for index in 1..=segments {
            let point = GlobalLocation(from.0 + (to.0 - from.0) * (index as f32 / segments as f32));
            if !allowed(point) {
                return false;
            }
            let Some(next_y) = self.walkable_height_near(point, prev_y) else {
                return false;
            };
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
                return false;
            }
            prev = point;
            prev_y = next_y;
        }
        true
    }

    pub fn next_waypoint(
        &self, from: GlobalLocation, to: GlobalLocation, allowed: impl Fn(GlobalLocation) -> bool,
    ) -> Option<GlobalLocation> {
        if self.clear_segment(from, to, &allowed) {
            return Some(to);
        }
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
    /// One region of flat, open ground at height 0.
    pub(crate) fn flat_for_test(region: Region) -> Self {
        struct Files(Region);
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
                file.extend([0; 1 + 4 + 4 + 96 * 96 * 8 + 97 * 97 * 4]);
                Ok(file)
            }
        }
        silkroad_navmesh::builder::NavmeshBuilder::build_from(&Files(region)).unwrap().into()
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
