//! Local reservations for ground actors. Ten map units are one metre. Leave
//! two extra units for both ends rounding to whole units in movement packets.
use crate::comp::pos::Position;
use crate::ext::Navmesh;
use cgmath::{InnerSpace, Vector2};
use silkroad_game_base::{GlobalLocation, GlobalPosition};
use silkroad_navmesh::collision::OBJECT_VERTICAL_TOLERANCE;
use std::collections::HashMap;

const GAP: f32 = 12.;
const CELL: f32 = 48.;
type Cell = (u32, u16, i32, i32);

struct Occupant {
    id: u64,
    at: GlobalPosition,
    future: bool,
    previous: Option<usize>,
}

/// Reuse the buckets and one contiguous array across ticks. Outdoor tile
/// boundaries are continuous, dungeon maps and instanced copies are not.
#[derive(Default)]
pub(crate) struct Space {
    heads: HashMap<Cell, usize>,
    occupants: Vec<Occupant>,
}

fn map(at: GlobalPosition) -> u16 {
    let region = at.region();
    if region.is_dungeon() {
        region.id()
    } else {
        0
    }
}

fn cell(x: f32) -> i32 {
    (x / CELL).floor() as i32
}

impl Space {
    pub fn clear(&mut self) {
        self.heads.clear();
        self.occupants.clear();
    }

    pub fn reserve(&mut self, id: u64, pos: &Position, at: GlobalPosition) {
        self.insert(id, pos, at, false);
    }

    pub fn destination(&mut self, id: u64, pos: &Position, at: GlobalPosition) {
        self.insert(id, pos, at, true);
    }

    fn insert(&mut self, id: u64, pos: &Position, at: GlobalPosition, future: bool) {
        let key = (pos.copy_number(), map(at), cell(at.0.x), cell(at.0.z));
        let previous = self.heads.insert(key, self.occupants.len());
        self.occupants.push(Occupant {
            id,
            at,
            previous,
            future,
        });
    }

    pub fn free(&self, id: u64, pos: &Position, at: GlobalPosition) -> bool {
        self.available(id, pos, at, true)
    }

    /// A reserved destination can still be crossed on the way elsewhere.
    pub fn passable(&self, id: u64, pos: &Position, at: GlobalPosition) -> bool {
        self.available(id, pos, at, false)
    }

    fn available(&self, id: u64, pos: &Position, at: GlobalPosition, include_future: bool) -> bool {
        let region = map(at);
        for x in cell(at.0.x - GAP)..=cell(at.0.x + GAP) {
            for z in cell(at.0.z - GAP)..=cell(at.0.z + GAP) {
                let mut index = self.heads.get(&(pos.copy_number(), region, x, z)).copied();
                while let Some(i) = index {
                    let other = &self.occupants[i];
                    let d = other.at.0 - at.0;
                    if other.id != id
                        && (include_future || !other.future)
                        && d.y.abs() <= OBJECT_VERTICAL_TOLERANCE
                        && d.x * d.x + d.z * d.z < GAP * GAP
                    {
                        return false;
                    }
                    index = other.previous;
                }
            }
        }
        true
    }

    /// Try both sides of the approach first, then expand in rings. Discard
    /// occupied candidates before doing any expensive navigation work.
    pub fn nearby(
        &self,
        id: u64,
        pos: &Position,
        center: GlobalPosition,
        rings: i32,
        nav: &Navmesh,
        allowed: impl Fn(GlobalLocation) -> bool,
    ) -> Option<GlobalPosition> {
        let delta = center.to_location().0 - pos.location().0;
        let start = if delta.magnitude2() > 0.01 {
            delta.y.atan2(delta.x) + std::f32::consts::FRAC_PI_2
        } else {
            (id % 12) as f32 * std::f32::consts::FRAC_PI_6
        };
        self.search(id, pos, center, (start, rings, false), nav, allowed)
    }

    pub fn along(
        &self,
        id: u64,
        pos: &Position,
        center: GlobalPosition,
        forward: Vector2<f32>,
        nav: &Navmesh,
        allowed: impl Fn(GlobalLocation) -> bool,
    ) -> Option<GlobalPosition> {
        self.search(id, pos, center, (forward.y.atan2(forward.x), 2, true), nav, allowed)
    }

    fn search(
        &self,
        id: u64,
        pos: &Position,
        center: GlobalPosition,
        (start, rings, forward): (f32, i32, bool),
        nav: &Navmesh,
        allowed: impl Fn(GlobalLocation) -> bool,
    ) -> Option<GlobalPosition> {
        let from = pos.position();
        for ring in 1..=rings {
            let count = 12 * ring;
            for i in 0..count {
                let index = if forward {
                    if i % 2 == 0 {
                        i / 2
                    } else {
                        -(i + 1) / 2
                    }
                } else {
                    (i % 2) * (count / 2) + i / 2
                };
                let angle = start + std::f32::consts::TAU * index as f32 / count as f32;
                let (s, c) = angle.sin_cos();
                let point = center.to_location() + Vector2::new(c, s) * (13. * ring as f32);
                let guess = point.with_y(center.0.y);
                if map(guess) != map(from) || !self.free(id, pos, guess) || !allowed(point) {
                    continue;
                }
                if let Some(y) = nav.raider_walk(from, point, &allowed) {
                    let end = point.with_y(y);
                    if (y - center.0.y).abs() <= OBJECT_VERTICAL_TOLERANCE
                        && !nav.is_closed_place(end)
                        && self.free(id, pos, end)
                    {
                        return Some(end);
                    }
                }
            }
        }
        None
    }
}
