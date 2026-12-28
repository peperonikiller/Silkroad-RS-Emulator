use super::*;
use crate::comp::pos::Position;
use crate::ext::Navmesh;
use crate::world::WorldData;
use cgmath::{Vector2, Vector3};
use silkroad_game_base::{GlobalLocation, Heading, LocalPosition};
use std::collections::{HashMap, VecDeque};

const PEAK: std::ops::RangeInclusive<u8> = 99..=102;

macro_rules! open {
    ($name:literal) => {
        pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os($name).unwrap(), "169841").unwrap()
    };
}

/// Every step that somebody on foot can take from here.
fn walk(navmesh: &Navmesh, start: Position) -> HashMap<(i32, i32), Position> {
    const STEP: f32 = 40.;
    let origin = start.location().0;
    let tile = |at: &Position| {
        let gap = at.location().0 - origin;
        ((gap.x / STEP).round() as i32, (gap.y / STEP).round() as i32)
    };
    let (mut seen, mut next) = (HashMap::from([(tile(&start), start)]), VecDeque::from([start]));
    while let Some(here) = next.pop_front() {
        for (dx, dz) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
            let there = GlobalLocation(here.location().0 + Vector2::new(dx, dz) * STEP);
            let Some(y) = navmesh.walk(&here, there, |_| true) else { continue };
            let there = Position::new(there.with_y(y), Heading(0.));
            if seen.insert(tile(&there), there).is_none() {
                next.push_back(there);
            }
        }
    }
    seen
}

#[test]
#[ignore = "exploration"]
fn explore_peak() {
    let media = open!("SILKROAD_MEDIA_PK2");
    WorldData::load_data_from(&media).unwrap();
    let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open!("SILKROAD_DATA_PK2"), |region| {
        (187..=193).contains(&region.x()) && (98..=103).contains(&region.y())
    }).unwrap();
    let navmesh = Navmesh::from(mesh);
    let gate = &WorldData::teleports()[&162];
    println!("gate {:?} {} {} {}", gate.spawn_region, gate.spawn_x, gate.spawn_y, gate.spawn_z);
    let at = LocalPosition(gate.spawn_region, Vector3::new(gate.spawn_x.into(), gate.spawn_y.into(), gate.spawn_z.into())).to_global();
    let seen = walk(&navmesh, Position::new(at, Heading(0.)));
    println!("tiles {}", seen.len());
    let (x0, x1) = (seen.keys().map(|k| k.0).min().unwrap(), seen.keys().map(|k| k.0).max().unwrap());
    let (z0, z1) = (seen.keys().map(|k| k.1).min().unwrap(), seen.keys().map(|k| k.1).max().unwrap());
    println!("x {x0}..{x1} z {z0}..{z1}");
    for z in (z0..=z1).rev().step_by(4) {
        let line: String = (x0..=x1).step_by(3).map(|x| match seen.get(&(x, z)) {
            _ if x.abs() < 2 && z.abs() < 3 => 'G',
            Some(p) => char::from_digit(((p.position().0.y + 3000.) / 200.).clamp(0., 35.) as u32, 36).unwrap(),
            None => '.',
        }).collect();
        println!("{z:5} {line}");
    }
    let _ = PEAK;
}

const PEAK_GATE: u32 = 162;
const CHASERS: [u32; 4] = [3868, 3869, 3872, 3873];

fn global(spot: &NpcPosition) -> Position {
    let place = LocalPosition(spot.region.into(), Vector3::new(spot.x, spot.y, spot.z));
    Position::new(place.to_global(), Heading(0.))
}

#[test]
fn the_places_follow_the_switch() {
    let mut npcs = NpcPositionList::from(vec![]);
    let mut systems = crate::config::GameConfig::default().systems;
    systems.quest_places = false;
    add(&systems, &mut npcs);
    assert_eq!(npcs.len(), 0);
    systems.quest_places = true;
    add(&systems, &mut npcs);
    assert_eq!(npcs.len(), PLACES.lines().count());
    assert_eq!(bosses().count(), 6);
    assert!([3877, 23632, 23633, 23634, 23635, 23636].into_iter().all(is_boss) && !is_boss(5950));
}

#[test]
fn only_the_roc_has_less_health_than_the_client_says() {
    assert_eq!(health(3877, 1_451_891_045), 114_709_499);
    assert_eq!(health(3877, 5), 5);
    assert_eq!([health(23636, 114_709_499), health(1933, 40)], [114_709_499, 40]);
}

/// Every place is on ground that somebody on foot reaches: the bosses from the gate of the peak,
/// the Slave Watchers from a Wing Tribe Chaser. Both clients draw the monsters from the same files.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn packed_places_can_be_reached_on_foot_and_the_models_exist() {
    let media = open!("SILKROAD_MEDIA_PK2");
    let data = open!("SILKROAD_DATA_PK2");
    WorldData::load_data_from(&media).unwrap();
    let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&data, |region| {
        region.is_dungeon() || (90..=112).contains(&region.y()) && (100..=200).contains(&region.x())
    }).unwrap();
    let navmesh = Navmesh::from(mesh);
    let client: NpcPositionList = NpcPosition::from(&media).unwrap().into();
    let gate = &WorldData::teleports()[&PEAK_GATE];
    let gate = LocalPosition(gate.spawn_region, Vector3::new(gate.spawn_x.into(), gate.spawn_y.into(), gate.spawn_z.into()));
    let gate = Position::new(gate.to_global(), Heading(0.));
    let peak = walk(&navmesh, gate);
    let mut stands: Vec<Position> = vec![];
    for line in PLACES.lines() {
        let spot = place(line);
        let here = global(&spot);
        assert_eq!(client.positions_of(spot.npc_id).count(), 0, "{line}: the client data has a place");
        let near = |seen: &HashMap<(i32, i32), Position>| seen.values().any(|step| step.distance_to(&here) < 40.);
        if is_boss(spot.npc_id) {
            assert!(near(&peak), "{line}: no way from the gate");
            assert!(here.distance_to(&gate) > 300., "{line}: too close to the gate");
            assert!(stands.iter().all(|other| other.distance_to(&here) > 300.), "{line}: too close to another");
            stands.push(here);
        } else if here.position().region().is_dungeon() {
            assert!(navmesh.dungeon_floor(here.position()).is_some_and(|floor| (floor - spot.y).abs() < 30.), "{line}");
        } else {
            let relative = CHASERS.iter().flat_map(|&id| client.positions_of(id)).map(global)
                .min_by(|a, b| a.distance_to(&here).total_cmp(&b.distance_to(&here))).unwrap();
            assert!(relative.distance_to(&here) < 400., "{line}: far from its relatives");
            assert!(navmesh.walk(&relative, here.location(), |_| true).is_some(), "{line}: no way to a relative");
        }
        let floor = navmesh.dungeon_floor(here.position()).or_else(|| navmesh.walkable_height(here.location())).unwrap();
        assert!((floor - here.position().0.y).abs() < 30., "{line}: floor {floor}");
    }
    let wanted: std::collections::BTreeSet<u32> = PLACES.lines().map(|line| place(line).npc_id).collect();
    let mut drawn = 0;
    crate::game::attendance::rewards::rows(&media, "characterdata.txt", |row| {
        if row[1].parse().is_ok_and(|id: u32| wanted.contains(&id)) {
            let model = format!("/res/{}", row[52].replace('\\', "/"));
            assert!(data.open_file(&model).is_ok(), "{model}");
            drawn += 1;
        }
    }).unwrap();
    assert_eq!(drawn, wanted.len());
}
