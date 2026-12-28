//! Navigation for public maps. A portal is an edge, never permission to teleport.
//! The player must actually enter its trigger or use the usual gate handler.
use super::{Plan, Position, WorldData};
use crate::ext::Navmesh;
use crate::game::{caves, recovery};
use cgmath::{MetricSpace, Vector2};
use silkroad_game_base::{GlobalLocation, LocalLocation};
use silkroad_navmesh::region::GridRegion;
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap, HashSet},
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub(super) struct Portal {
    pub at: Position,
    pub arrival: Position,
}
pub(super) fn zones(nav: &Navmesh, region: u16, level: u8, cap: u8) -> Vec<Portal> {
    let mut result = Vec::new();
    for zone in nav.zones(region.into()) {
        let (x, y, z) = zone.centre();
        let p = LocalLocation(region.into(), Vector2::new(x, z)).to_global();
        if p.region().id() != region {
            continue;
        }
        let raw = Position::new(p.with_y(y), silkroad_game_base::Heading(0.));
        let Some(id) = caves::zone_at(&raw, nav) else { continue };
        let Some(link) = WorldData::gate_links()
            .iter()
            .find(|l| l.source_id == id && l.cost == 0 && caves::ends(l).is_some())
        else {
            continue;
        };
        if !link.available(level, cap) || link.key().is_some() {
            continue;
        }
        let Some(arrival) = recovery::gate_position(link.target_id, nav) else {
            continue;
        };
        // The trigger's geometric centre can be above the walking surface.
        let mut found = None;
        'near: for r in [0., 8., 16., 24., 36., 50., 70., 100.] {
            for i in 0..16 {
                let a = i as f32 * std::f32::consts::TAU / 16.;
                let q = p + Vector2::new(a.cos(), a.sin()) * r;
                let h = if region >= 32768 {
                    nav.dungeon(q.region()).and_then(|m| {
                        m.heights(q.to_local().1.x, q.to_local().1.y)
                            .min_by(|a, b| (a - y).abs().total_cmp(&(b - y).abs()))
                    })
                } else {
                    nav.walkable_height(q)
                };
                if let Some(h) = h {
                    let at = Position::new(q.with_y(h), raw.rotation());
                    if caves::zone_at(&at, nav) == Some(id) {
                        found = Some(at);
                        break 'near;
                    }
                }
                if r == 0. {
                    break;
                }
            }
        }
        if let Some(at) = found {
            result.push(Portal { at, arrival })
        }
    }
    result
}
pub(super) fn entrance(nav: &Navmesh, dest: &Position, level: u8, cap: u8) -> Result<Portal, &'static str> {
    let way = caves::ways_in(nav)
        .get(&dest.location().region())
        .copied()
        .ok_or("No open public entrance. Enter the instance first")?;
    if level < way.level {
        return Err("Level too low for this dungeon");
    }
    let id = way.entrance.ref_id;
    for region in way.entrance.spawn_region.with_grid_neighbours() {
        if let Some(port) = zones(nav, region.id(), level, cap)
            .into_iter()
            .find(|p| caves::zone_at(&p.at, nav) == Some(id))
        {
            return Ok(port);
        }
    }
    Err("Use the dungeon gate manually. The entrance has special requirements")
}

pub(super) fn faster(from: &Position, goal: &Position, gate: &Portal, gold: u64, fare: u64, reserve: u64) -> bool {
    // Allow about 15 seconds for interacting, loading and resuming at 6 m/s.
    gold.checked_sub(fare).is_some_and(|left| left >= reserve)
        && from.distance_to(&gate.at).sqrt() + 900. + gate.arrival.distance_to(goal).sqrt()
            < from.distance_to(goal).sqrt()
}

#[derive(Clone, Copy)]
pub(super) struct Step {
    pub at: Position,
    pub arrival: Option<Position>,
}
type Key = (i32, i32, i32);
fn key(p: Position) -> Key {
    let v = p.position().0;
    (
        (v.x / 80.).floor() as i32,
        (v.z / 80.).floor() as i32,
        (v.y / 30.).round() as i32,
    )
}
struct Node {
    at: Position,
    prev: Key,
    cost: u32,
    via: Option<Portal>,
}
pub(super) struct Search {
    open: BinaryHeap<Reverse<(u32, u32, Key)>>,
    seen: HashMap<Key, Node>,
    closed: HashSet<Key>,
    exits: HashMap<u16, Vec<Portal>>,
}
impl Search {
    pub fn new(pos: Position) -> Self {
        let k = key(pos);
        Self {
            closed: HashSet::new(),
            open: BinaryHeap::from([Reverse((0, 0, k))]),
            seen: HashMap::from([(
                k,
                Node {
                    at: pos,
                    prev: k,
                    cost: 0,
                    via: None,
                },
            )]),
            exits: HashMap::new(),
        }
    }
    pub fn advance(
        &mut self,
        nav: &Navmesh,
        end: &Position,
        level: u8,
        cap: u8,
        budget: &mut Duration,
    ) -> Result<Option<Vec<Step>>, &'static str> {
        let start = Instant::now();
        let limit = (*budget).min(Duration::from_millis(3));
        let target = end.location().region().id();
        while start.elapsed() < limit {
            let Some(Reverse((_, cost, k))) = self.open.pop() else {
                return Err("No connected floor route. Check the entrance and floor");
            };
            if self.seen.len() > 160000 {
                return Err("Dungeon route too complex");
            }
            if self.seen[&k].cost != cost || !self.closed.insert(k) {
                continue;
            }
            let at = self.seen[&k].at;
            let region = at.location().region().id();
            let exits = self
                .exits
                .entry(region)
                .or_insert_with(|| zones(nav, region, level, cap));
            let allow = |p: GlobalLocation| p.region().id() == region;
            if region == target && at.distance_to(end) <= 600f32.powi(2) && nav.clear_segment(&at, end, allow) {
                let mut path = vec![Step {
                    at: *end,
                    arrival: None,
                }];
                let mut prev = k;
                loop {
                    let node = &self.seen[&prev];
                    if node.prev == prev {
                        break;
                    }
                    path.push(match node.via {
                        Some(p) => Step {
                            at: p.at,
                            arrival: Some(p.arrival),
                        },
                        None => Step {
                            at: node.at,
                            arrival: None,
                        },
                    });
                    prev = node.prev;
                }
                *budget = budget.saturating_sub(start.elapsed());
                return Ok(Some(path));
            }
            let mut push = |point: Position, c: u32, via: Option<Portal>| {
                let next = key(point);
                if self.closed.contains(&next) || self.seen.get(&next).is_some_and(|n| n.cost <= c) {
                    return;
                }
                let r = point.location().region().id();
                let estimate = if r == target {
                    point.distance_to(end).sqrt() * 1.4
                } else {
                    exits
                        .iter()
                        .filter(|p| p.arrival.location().region().id().abs_diff(target) < r.abs_diff(target))
                        .map(|p| {
                            p.at.distance_to(&point).sqrt()
                                + if p.arrival.location().region().id() == target {
                                    p.arrival.distance_to(end).sqrt()
                                } else {
                                    0.
                                }
                        })
                        .reduce(f32::min)
                        .unwrap_or(0.)
                };
                self.seen.insert(
                    next,
                    Node {
                        at: point,
                        cost: c,
                        prev: k,
                        via,
                    },
                );
                self.open
                    .push(Reverse((c + (estimate.min(40000.) / 5.) as u32, c, next)));
            };
            for p in exits.iter() {
                let next = p.arrival.location().region().id();
                if next < 32768 || (32772..=32775).contains(&region) && next.abs_diff(target) > region.abs_diff(target)
                {
                    continue;
                }
                if at.distance_to(&p.at) < 180f32.powi(2) && nav.clear_segment(&at, &p.at, allow) {
                    push(p.arrival, cost + 80, Some(*p));
                }
            }
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let dest = GlobalLocation(Vector2::new(
                    ((k.0 + dx) as f32 + 0.5) * 80.,
                    ((k.1 + dz) as f32 + 0.5) * 80.,
                ));
                if self.closed.contains(&(k.0 + dx, k.1 + dz, k.2)) {
                    continue;
                }
                if let Some(y) = nav.walk(&at, dest, allow) {
                    push(
                        at.beside(dest.with_y(y), at.rotation()),
                        cost + if dx * dz == 0 { 10 } else { 14 },
                        None,
                    )
                }
            }
        }
        *budget = budget.saturating_sub(start.elapsed());
        Ok(None)
    }
}

pub(super) fn resolve(nav: &Navmesh, from: Position, plan: &Plan) -> Result<Position, &'static str> {
    let saved = plan.dungeon_training.as_ref().ok_or("Save a dungeon center")?;
    let region = saved.region.into();
    if !(32768..32800).contains(&saved.region)
        || !saved.height.is_finite()
        || !saved.point.iter().all(|v| v.is_finite() && v.abs() < 2457.6)
    {
        return Err("Invalid dungeon center");
    }
    if from.copy_number() != 0 && from.location().region() != region {
        return Err("Leave the current instance first");
    }
    let local = Vector2::new(saved.point[0], saved.point[1]) * 10.;
    let dest = LocalLocation(region, local).to_global();
    let height = nav
        .dungeon(region)
        .ok_or("Dungeon not open")?
        .heights(local.x, local.y)
        .min_by(|a, b| {
            (a - saved.height * 10.)
                .abs()
                .total_cmp(&(b - saved.height * 10.).abs())
        })
        .ok_or("Choose a point on the dungeon floor")?;
    let center = from.beside(dest.with_y(height), from.rotation());
    if caves::zone_at(&center, nav).is_some() {
        return Err("Move the training center away from the gate");
    }
    Ok(center)
}

#[cfg(test)]
mod tests {
    use super::*;
    use silkroad_game_base::Heading;
    fn pos(region: u16, x: f32, z: f32, y: f32) -> Position {
        Position::new(
            LocalLocation(region.into(), Vector2::new(x, z)).to_global().with_y(y),
            Heading(0.),
        )
    }
    #[test]
    fn shortcut_must_save_time_and_leave_the_reserve() {
        let here = pos(25000, 10., 20., 0.);
        let far = pos(25010, 100., 20., 0.);
        let p = Portal { at: here, arrival: far };
        assert!(faster(&here, &far, &p, 6000, 5000, 1000));
        assert!(!faster(&here, &far, &p, 5999, 5000, 1000));
        assert!(!faster(&here, &here, &p, 6000, 5000, 0));
    }
    #[test]
    #[ignore = "Needs private game packs"]
    fn public_gate_walks() {
        let open = |name| {
            pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(name).unwrap(), crate::world::BLOWFISH_KEY)
                .unwrap()
        };
        let media = open("SILKROAD_MEDIA_PK2");
        WorldData::load_data_from(&media).unwrap();
        caves::load(&media).unwrap();
        let nav: Navmesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open("SILKROAD_DATA_PK2"), |r| {
            r.is_dungeon() || (160..=174).contains(&r.x()) && (95..=107).contains(&r.y())
        })
        .unwrap()
        .into();
        let goal = |id| recovery::gate_position(id, &nav).unwrap();
        let start = entrance(&nav, &goal(59), 90, 140).unwrap();
        println!(
            "entrance {:?} {:?} ",
            super::super::xy(&start.at),
            super::super::xy(&start.arrival)
        );
        assert!(entrance(&nav, &goal(59), 69, 140).is_err());
        for id in [32769, 32775, 32774, 32773, 32772] {
            let exits = zones(&nav, id, 100, 140);
            println!(
                "{} {:?} exits",
                id,
                exits.iter().map(|p| caves::zone_at(&p.at, &nav)).collect::<Vec<_>>()
            );
            if id == 32769 {
                let mut decks = HashMap::new();
                for x in (-3500..3500).step_by(40) {
                    for z in (-3500..3500).step_by(40) {
                        for h in nav.dungeon(id.into()).unwrap().heights(x as f32, z as f32) {
                            *decks.entry((h / 100.).round() as i32).or_insert(0) += 1
                        }
                    }
                }
                println!("deck heights {decks:?}");
            }
        }
        for (a, b) in [(56, 59), (59, 62), (59, 126), (126, 132), (132, 126)] {
            let mut search = Search::new(goal(a));
            let path = search.advance(&nav, &goal(b), 100, 140, &mut Duration::from_secs(120));
            let mut budget = Duration::from_secs(120);
            let mut result = path;
            while matches!(result, Ok(None)) && !budget.is_zero() {
                result = search.advance(&nav, &goal(b), 100, 140, &mut budget)
            }
            println!(
                "route {a}->{b} visited {} cells, {:?}",
                search.seen.len(),
                result.as_ref().map(|p| p.as_ref().map(|p| p.len()))
            );
            let mut here = goal(a);
            for step in result.unwrap().unwrap().iter().rev() {
                assert!(nav.clear_segment(&here, &step.at, |p| p.region() == here.location().region()));
                here = step.arrival.unwrap_or(step.at);
            }
        }
    }
}
