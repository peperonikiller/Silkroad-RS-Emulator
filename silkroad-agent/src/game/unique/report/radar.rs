//! Private operator view. No coordinates or names are added to the public report.
//! Collect outdoor sectors only while the console is in use.
use super::{label, Position, WorldData};
use serde_json::{json, Value};
use silkroad_data::DataEntry;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Scan(BTreeMap<u16, Sector>);

#[derive(Default)]
struct Sector {
    counts: [usize; 3],
    points: Vec<(i32, i32, Target)>,
}

pub(super) enum Target {
    Player(String),
    Monster(u32, bool),
}

#[derive(Default)]
struct Cache {
    requested: Option<Instant>,
    last: Option<(Instant, Arc<Scan>)>,
}

static CACHE: Mutex<Cache> = Mutex::new(Cache {
    requested: None,
    last: None,
});

pub(super) fn requested() -> bool {
    let Ok(mut cache) = CACHE.lock() else { return false };
    if cache.requested.is_some_and(|t| t.elapsed() < Duration::from_secs(20)) {
        return true;
    }
    cache.last = None;
    false
}

impl Scan {
    pub(super) fn add(&mut self, place: &Position, target: Target) {
        if place.copy_number() != 0 || place.location().region().is_dungeon() {
            return;
        }
        let p = place.as_protocol();
        let sector = self.0.entry(p.region).or_default();
        sector.counts[match &target {
            Target::Player(_) => 0,
            Target::Monster(_, false) => 1,
            Target::Monster(_, true) => 2,
        }] += 1;
        sector.points.push((p.pos_x as i32, p.pos_z as i32, target));
    }

    pub(super) fn publish(self) {
        if let Ok(mut cache) = CACHE.lock() {
            cache.last = Some((Instant::now(), Arc::new(self)));
        }
    }
}

pub(crate) fn read(region: u16) -> Value {
    let snapshot = CACHE.lock().ok().and_then(|mut cache| {
        cache.requested = Some(Instant::now());
        cache.last.clone()
    });
    let Some((at, scan)) = snapshot.filter(|(t, _)| t.elapsed() < Duration::from_secs(10)) else {
        return json!({"waiting":true});
    };
    let sectors: Vec<_> = scan.0.iter().map(|(id, s)| (*id, s.counts)).collect();
    let points: Vec<_> = scan
        .0
        .get(&region)
        .into_iter()
        .flat_map(|s| &s.points)
        .take(4096)
        .map(|(x, z, target)| match target {
            Target::Player(name) => json!([x, z, 0, name]),
            Target::Monster(id, boss) => {
                let name = WorldData::characters()
                    .find_id(*id)
                    .map(|m| label(m.code()))
                    .unwrap_or("Unknown");
                json!([x, z, if *boss { 2 } else { 1 }, name, id])
            },
        })
        .collect();
    json!({"sectors":sectors,"points":points,"age":at.elapsed().as_secs()})
}
