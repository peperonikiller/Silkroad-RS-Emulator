//! A hunt is local to one dungeon map and one live copy. Never persist a copy
//! number as a destination or resolve an indoor point on the outdoor grid.
use super::{Position, Run};
use crate::ext::Navmesh;
use cgmath::Vector2;
use silkroad_game_base::{GlobalPosition, LocalLocation};

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Center {
    pub(super) region: u16,
    pub(super) point: [f32; 2],
    pub(super) height: f32,
}

pub(super) fn key(pos: &Position) -> Option<String> {
    let region = pos.location().region();
    region
        .is_dungeon()
        .then(|| format!("{}:{}", region.id(), pos.copy_number()))
}

pub(super) fn same_map(a: &Position, b: &Position) -> bool {
    let region = a.location().region();
    let other = b.location().region();
    a.copy_number() == b.copy_number() && (region == other || (!region.is_dungeon() && !other.is_dungeon()))
}

// Exclude actors directly above/below us on a different deck. A height
// difference alone is normal on stairs, so check for overlapping surfaces.
pub(super) fn visible(nav: Option<&Navmesh>, from: &Position, at: &Position) -> bool {
    if !same_map(from, at) {
        return false;
    }
    if !from.location().region().is_dungeon() {
        return true;
    }
    let Some(nav) = nav else { return false };
    let height = from.position().0.y;
    let different_deck =
        |floor: f32| (floor - at.position().0.y).abs() > silkroad_navmesh::collision::OBJECT_VERTICAL_TOLERANCE;
    !nav.dungeon_floor(at.location().with_y(height))
        .is_some_and(different_deck)
}

pub(super) fn destination(from: Position, nav: &Navmesh, saved: Option<&Center>) -> Result<Position, &'static str> {
    let region = from.location().region();
    nav.dungeon_floor(from.position()).ok_or("No dungeon floor here")?;
    let Some(saved) = saved.filter(|s| s.region == region.id()) else {
        return Ok(from);
    };
    let [x, z] = saved.point;
    if !x.is_finite() || !z.is_finite() || !saved.height.is_finite() {
        return Err("Invalid dungeon center");
    }
    let point = LocalLocation(region, Vector2::new(x, z) * 10.).to_global();
    if point.region() != region {
        return Err("Invalid dungeon center");
    }
    let y = nav
        .dungeon_floor(point.with_y(saved.height * 10.))
        .ok_or("Choose a point on this floor")?;
    let center = from.beside(point.with_y(y), from.rotation());
    if from.distance_to(&center) > 1500_f32.powi(2) || !visible(Some(nav), &from, &center) {
        return Err("Move closer to the dungeon center or use Follow me");
    }
    Ok(center)
}

pub(super) fn step(nav: &Navmesh, from: &Position, to: &Position) -> Option<GlobalPosition> {
    if !same_map(from, to) {
        return None;
    }
    let region = from.location().region();
    let allow = |p: silkroad_game_base::GlobalLocation| p.region() == region;
    let next = nav.next_waypoint(from, to, allow)?;
    Some(next.with_y(nav.walk(from, next, allow)?))
}

// Small, cached 5 m floor samples for the character's radar. These show
// terrain only. Door, wall and path checks always use the full mesh.
#[derive(serde::Serialize)]
pub(super) struct Radar {
    origin: [f32; 2],
    step: f32,
    rows: Vec<String>,
    #[serde(skip)]
    anchor: Position,
}

impl Run {
    pub(super) fn radar(&mut self, nav: Option<&Navmesh>, at: &Position) -> Option<&Radar> {
        if !at.location().region().is_dungeon() {
            self.radar = None;
            return None;
        }
        let nav = nav?;
        if self.radar.as_ref().is_none_or(|r| {
            !same_map(at, &r.anchor)
                || at.distance_to(&r.anchor) > 100_f32.powi(2)
                || (at.position().0.y - r.anchor.position().0.y).abs() > 25.
        }) {
            let [x, z] = super::xy(at);
            let origin = [x.round() - 100., z.round() - 100.];
            let region = at.location().region();
            let mesh = nav.dungeon(region)?;
            let rows = (0..41)
                .map(|j| {
                    (0..41)
                        .map(|i| {
                            let x = (origin[0] + 5. * i as f32) * 10.;
                            let z = (origin[1] + 5. * j as f32) * 10.;
                            if mesh.height(x, z, Some(at.position().0.y)).is_some() {
                                '1'
                            } else {
                                '0'
                            }
                        })
                        .collect()
                })
                .collect();
            self.radar = Some(Radar {
                origin,
                step: 5.,
                rows,
                anchor: *at,
            });
        }
        self.radar.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Approach, supply, xy};
    use super::*;
    use crate::comp::pos::Copied;
    use bevy::prelude::Entity;
    use silkroad_game_base::{Heading, LocalPosition};
    use silkroad_navmesh::{GlobalNavmesh, dungeon::DungeonMesh};
    use std::time::Duration;

    const JANGAN: u16 = 0x8007;
    fn pos(region: u16, x: f32, y: f32, z: f32) -> Position {
        Position::new(
            LocalPosition(region.into(), cgmath::Vector3::new(x, y, z)).to_global(),
            Heading(0.),
        )
    }
    fn nav() -> Navmesh {
        let mut mesh = GlobalNavmesh::default();
        let floors = [([-500., -500.], [500., 500.], 0.), ([-500., -500.], [500., 500.], 200.)];
        mesh.insert_dungeon(
            JANGAN.into(),
            DungeonMesh::flat(&floors, &[([0., -500.], [0., 50.], 0.)]),
        );
        mesh.into()
    }
    #[test]
    fn roaming_stays_in_radius_on_this_floor_and_avoids_walls() {
        let mesh=nav();
        let here=pos(JANGAN,-10.,0.,0.);
        let center=pos(JANGAN,-80.,0.,0.);
        let mut points=std::collections::HashSet::new();
        for n in 0..100 {
            let p=super::super::roam::point(&mesh,&here,&center,10000.,n as f32/100.).unwrap();
            assert!(mesh.clear_segment(&here,p,|_|true));
            assert!(p.0.y.abs()<1.);
            assert!(center.distance_to(&here.beside(p,here.rotation())) <= 10000.);
            points.insert((p.0.x as i32,p.0.z as i32));
        }
        assert!(points.len()>10);
    }
    fn start(at: Position, center: serde_json::Value, offline: bool) -> Run {
        let mut cfg: serde_json::Value = serde_json::from_str(super::super::tests::SETTINGS).unwrap();
        cfg["training"] = serde_json::json!([6444, 1059]);
        cfg["dungeonTraining"] = center;
        cfg["webDungeon"] = serde_json::json!(key(&at));
        cfg["offline"] = offline.into();
        cfg["supply"] = serde_json::json!({"enabled":true});
        let mut run = Run::new(at);
        run.receive(Duration::ZERO, 1, Some(run.key.clone()), &cfg.to_string(), at);
        assert!(!run.plan.as_ref().unwrap().supply.enabled);
        run
    }

    #[test]
    fn cave_start_preserves_copy_ignores_outdoors_and_rejects_other_decks() {
        let nav = nav();
        let a = pos(JANGAN, -100., 0., -100.);
        let copy = |n: u32| Copied::new(n.try_into().unwrap(), a.position());
        let here = a.inside(copy(1));
        assert_eq!(xy(&here), [-10., -10.]);
        assert!(!visible(Some(&nav), &here, &a.inside(copy(2))));
        assert!(!visible(
            Some(&nav),
            &here,
            &pos(JANGAN, -100., 200., -100.).inside(copy(1))
        ));
        // An offline restart must leave via town, never resume in a private copy.
        let mut detached = start(here, serde_json::Value::Null, true);
        assert!(supply::select_training(&mut detached, here, Some(&nav), Duration::ZERO).is_err());
        let mut run = start(here, serde_json::Value::Null, false);
        supply::select_training(&mut run, here, Some(&nav), Duration::ZERO).unwrap();
        assert!(run.trip.is_none());
        assert_eq!(run.center.copy_number(), 1);
        assert!(!run.plan.as_ref().unwrap().offline);
        let mut wrong = start(
            here,
            serde_json::json!({"region":JANGAN,"height":20,"point":[-10,-10]}),
            false,
        );
        assert!(supply::select_training(&mut wrong, here, Some(&nav), Duration::ZERO).is_err());
        let mut moved = start(
            here,
            serde_json::json!({"region":JANGAN,"height":0,"point":[25,-10]}),
            false,
        );
        supply::select_training(&mut moved, here, Some(&nav), Duration::ZERO).unwrap();
        assert!(moved.trip.is_some());
        assert_eq!(moved.center.copy_number(), 1);
        assert_eq!(xy(&moved.center), [25., -10.]);
        let mut next = start(
            here,
            serde_json::json!({"region":0x8006,"height":0,"point":[25,-10]}),
            false,
        );
        supply::select_training(&mut next, here, Some(&nav), Duration::ZERO).unwrap();
        assert_eq!(xy(&next.center), xy(&here));
        let mut cfg: serde_json::Value = serde_json::from_str(super::super::tests::SETTINGS).unwrap();
        cfg["webDungeon"] = serde_json::json!(key(&here));
        run.receive(
            Duration::ZERO,
            2,
            Some(run.key.clone()),
            &cfg.to_string(),
            a.inside(copy(2)),
        );
        assert!(run.plan.is_none());
    }

    #[test]
    fn dungeon_hunt_walks_around_wall_before_attacking() {
        let nav = nav();
        let here = pos(JANGAN, -80., 0., 0.);
        let target = pos(JANGAN, 80., 0., 0.);
        let e = Entity::PLACEHOLDER;
        let mut run = Run::chasing_for_test(here, e, 30);
        let mut actor = here;
        let mut budget = Duration::from_secs(1);
        assert!(!nav.clear_segment(&here, &target, |_| true));
        for n in 0..10 {
            match run.approach(&nav, &actor, e, &target, 30., None, Duration::from_secs(n), &mut budget) {
                Some(Approach::Walk(p)) => {
                    assert!(nav.clear_segment(&actor, p, |_| true));
                    actor = here.beside(p, here.rotation());
                },
                Some(Approach::Attack) if n > 0 => return,
                _ => panic!("lost target at step {n}"),
            }
        }
        panic!("did not approach");
    }

    #[test]
    #[ignore = "Requires isolated Media and Data packs"]
    fn packed_jangan_and_donwhang_hunt_centers() {
        let open = |name| {
            pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(name).unwrap(), crate::world::BLOWFISH_KEY)
                .unwrap()
        };
        let media = open("SILKROAD_MEDIA_PK2");
        let npcs: crate::ext::NpcPositionList = silkroad_data::npc_pos::NpcPosition::from(&media).unwrap().into();
        let nav: Navmesh =
            silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open("SILKROAD_DATA_PK2"), |r| r.is_dungeon())
                .unwrap()
                .into();
        for region in [JANGAN, 0x8006, 0x8005, 0x8004, 0x8001, 0x8010] {
            let mut count = 0;
            for spawn in npcs.iter().filter(|s| s.region == region && (s.x, s.z) != (0., 0.)) {
                let here = pos(region, spawn.x, spawn.y, spawn.z);
                let mut run = start(
                    here,
                    serde_json::json!({"region":region,"height":spawn.y/10.,"point":xy(&here)}),
                    false,
                );
                supply::select_training(&mut run, here, Some(&nav), Duration::ZERO).unwrap();
                assert!(here.distance_to(&run.center) < 0.01);
                if count == 0 {
                    let radar = run.radar(Some(&nav), &here).unwrap();
                    assert!(radar.rows.iter().any(|s| s.contains('1')));
                }
                count += 1;
            }
            println!("map {region:x}: {count} spawn centers");
            assert!(count > 0);
        }
    }
}
