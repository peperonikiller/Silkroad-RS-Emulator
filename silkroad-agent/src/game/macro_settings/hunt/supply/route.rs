//! Bounded outdoor route for the web hunt. Keep a search across ticks so a
//! wall, river or closed courtyard doesn't force a straight-line guess.
use super::Navmesh;
use cgmath::{MetricSpace, Vector2};
use silkroad_game_base::{GlobalLocation, GlobalPosition};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::time::{Duration, Instant};

const MAX_LEG: f32 = 850.;

#[derive(Default)]
pub(super) struct Route {
    destination: Option<GlobalLocation>,
    search: Option<Box<Search>>,
    legs: Vec<GlobalLocation>,
}

impl Route {
    /// None means the search is still working. Share a frame budget across
    /// hunters, and yield even when the frontier contains stale entries.
    pub(super) fn next(
        &mut self,
        nav: &Navmesh,
        from: GlobalPosition,
        to: GlobalLocation,
        budget: &mut Duration,
    ) -> Result<Option<GlobalPosition>, &'static str> {
        if self.destination.map(|d| d.0) != Some(to.0) {
            *self = Self {
                destination: Some(to),
                ..Self::default()
            };
        }
        if budget.is_zero() {
            return Ok(None);
        }
        let started = Instant::now();
        let result = self.plan(nav, from, to, started, (*budget).min(Duration::from_millis(1)));
        *budget = budget.saturating_sub(started.elapsed());
        result
    }

    fn plan(
        &mut self,
        nav: &Navmesh,
        from: GlobalPosition,
        to: GlobalLocation,
        started: Instant,
        budget: Duration,
    ) -> Result<Option<GlobalPosition>, &'static str> {
        if self.legs.is_empty() {
            if self.search.is_none() && from.to_location().0.distance(to.0) <= MAX_LEG {
                if let Some(y) = nav.raider_walk(from, to, |_| true) {
                    return Ok(Some(to.with_y(y)));
                }
            }
            let search = self.search.get_or_insert_with(|| Box::new(Search::new(from, to)));
            let Some(path) = search.advance(nav, started, budget)? else {
                return Ok(None);
            };
            self.legs = path;
            self.search = None;
        }
        // String-pull only over verified player strides from the actual
        // position. A door may have closed since the route was planned.
        for j in self.legs.len().saturating_sub(24)..self.legs.len() {
            let next = self.legs[j];
            let distance = from.to_location().0.distance(next.0);
            if !(1.0..=MAX_LEG).contains(&distance) {
                continue;
            }
            if let Some(y) = nav.raider_walk(from, next, |_| true) {
                self.legs.truncate(j);
                return Ok(Some(next.with_y(y)));
            }
        }
        self.legs.clear();
        Ok(None)
    }
}

// Four metre grid, retaining elevation to distinguish bridges from ground.
type Key = (i32, i32, i32);
struct Node {
    position: GlobalPosition,
    previous: Key,
    cost: u32,
}
struct Search {
    end: GlobalLocation,
    open: BinaryHeap<Reverse<(u32, u32, Key)>>,
    visited: HashMap<Key, Node>,
}
const GRID: f32 = 40.;
const LIMIT: usize = 40_000;
fn key(p: GlobalPosition) -> Key {
    (
        (p.0.x / GRID).floor() as i32,
        (p.0.z / GRID).floor() as i32,
        (p.0.y / 20.).round() as i32,
    )
}
impl Search {
    fn new(start: GlobalPosition, end: GlobalLocation) -> Self {
        let k = key(start);
        Self {
            end,
            open: BinaryHeap::from([Reverse((0, 0, k))]),
            visited: HashMap::from([(
                k,
                Node {
                    position: start,
                    previous: k,
                    cost: 0,
                },
            )]),
        }
    }
    fn advance(
        &mut self,
        nav: &Navmesh,
        started: Instant,
        budget: Duration,
    ) -> Result<Option<Vec<GlobalLocation>>, &'static str> {
        for _ in 0..64 {
            if started.elapsed() >= budget {
                break;
            }
            let Some(Reverse((_, cost, k))) = self.open.pop() else {
                return Err("No connected walking route");
            };
            let origin = &self.visited[&k];
            if origin.cost != cost {
                continue;
            }
            let from = origin.position;
            let distance = from.to_location().0.distance(self.end.0);
            if distance <= GRID * 1.5 && nav.raider_walk(from, self.end, |_| true).is_some() {
                // Store in reverse order for cheap consumption at the next stop.
                let mut route = vec![self.end];
                let mut node = k;
                while self.visited[&node].previous != node {
                    let n = &self.visited[&node];
                    route.push(n.position.to_location());
                    node = n.previous;
                }
                return Ok(Some(route));
            }
            if self.visited.len() >= LIMIT {
                return Err("Walking route too complex");
            }
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let (x, z) = (k.0 + dx, k.1 + dz);
                let dest = GlobalLocation(Vector2::new((x as f32 + 0.5) * GRID, (z as f32 + 0.5) * GRID));
                let next_cost = cost + if dx * dz == 0 { 10 } else { 14 };
                let Some(h) = nav.raider_walk(from, dest, |_| true) else {
                    continue;
                };
                let pos = dest.with_y(h);
                let tile = key(pos);
                if self.visited.get(&tile).is_some_and(|v| v.cost <= next_cost) {
                    continue;
                }
                self.visited.insert(
                    tile,
                    Node {
                        position: pos,
                        previous: k,
                        cost: next_cost,
                    },
                );
                // Slightly weight the remaining distance to bound work on long trips.
                let estimate = (dest.0.distance(self.end.0) * 13. / GRID) as u32;
                self.open.push(Reverse((next_cost + estimate, next_cost, tile)));
            }
        }
        Ok(None)
    }
}
