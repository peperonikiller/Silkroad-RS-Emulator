//! Every fortress on the shipped map. Only the Bandit fortress was played.
use super::super::catalog::{self, FORTRESSES};
use super::*;
use crate::ext::{Gates, NpcPositionList};
use crate::game::recovery::gate_position;
use crate::world::WorldData;
use silkroad_data::npc_pos::NpcPosition;
use silkroad_game_base::GlobalPosition;
use silkroad_navmesh::region::GridRegion;
use silkroad_navmesh::stride::Stride;
use std::collections::{BTreeSet, HashSet};

/// No fortress has a structure without a body, and none has two at the same place.
#[test]
fn everything_that_closes_a_way_has_a_body() {
    for fortress in &FORTRESSES {
        for place in places(fortress.id) {
            assert!(place.door().is_some(), "{} {}", fortress.id, place.id);
            if let Some([left, right, back, front]) = place.bounds {
                assert!(left < -30. && right > 30. && back < -3. && front > 3., "{}", place.id);
            }
        }
    }
}

/// Walks as the client does, in short steps over floors and bridges.
fn gets_through(mesh: &Navmesh, from: GlobalPosition, to: GlobalLocation) -> bool {
    const STEP: f32 = 5.;
    let way = to.0 - from.to_location().0;
    let steps = (way.x.hypot(way.y) / STEP).ceil();
    let mut here = from;
    (0..steps as u32).all(|_| {
        let next = GlobalLocation(here.to_location().0 + way / steps);
        let height = match mesh.player_stride(here, next) {
            Stride::Blocked => return false,
            Stride::Object(height) => Some(height),
            Stride::Ground => mesh.ground_height(next),
            Stride::Unknown => mesh.height_for(next),
        };
        here = next.with_y(height.unwrap_or(here.0.y));
        true
    })
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives, and run this test alone"]
fn the_ways_of_every_fortress_work_on_the_shipped_map() {
    let open = |name: &str| pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(name).unwrap(), "169841").unwrap();
    let media = open("SILKROAD_MEDIA_PK2");
    WorldData::load_data_from(&media).unwrap();
    catalog::load(&media).unwrap();
    let people: NpcPositionList = NpcPosition::from(&media).unwrap().into();
    let gates = |fortress: u32| {
        WorldData::teleports().values().filter(move |gate| {
            catalog::is_gate(gate.ref_id) && fortress_of(gate.ref_id) == Some(fortress)
        })
    };
    let near: HashSet<u16> = FORTRESSES
        .iter()
        .flat_map(|one| places(one.id).map(|place| place.stand().location().region()).chain(gates(one.id).map(|gate| gate.spawn_region)))
        .flat_map(|region| region.with_grid_neighbours())
        .map(|region| region.id())
        .collect();
    let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open("SILKROAD_DATA_PK2"), |region| near.contains(&region.id()));
    let mut mesh = Navmesh::from(mesh.unwrap());
    let mut wrong = Vec::new();
    for fortress in &FORTRESSES {
        let id = fortress.id;
        // Whoever returns, enters or is thrown out stands on open ground.
        let mut arrivals = 0;
        for gate in gates(id) {
            arrivals += 1;
            let place = gate_position(gate.ref_id, &mesh).unwrap();
            if mesh.trapped(place.position())
                || mesh.is_closed_place(place.position())
                || mesh.height_for(place.location()).is_none() {
                wrong.push(format!("{id}: nobody can leave the place of gate {}", gate.ref_id));
            }
        }
        assert!(arrivals >= 5, "{id}: {arrivals}");
        assert!(gate_position(fortress.return_gate(), &mesh).is_some() && gate_position(fortress.field_gate(), &mesh).is_some());

        // A gate lets people through, and closed it does not.
        for place in places(id).filter(|place| place.kind == Kind::Gate) {
            let centre = place.at.to_global();
            let side = |far: f32| {
                let at = centre.to_location().0 + cgmath::Vector2::new(-place.yaw.sin(), place.yaw.cos()) * far;
                GlobalLocation(at)
            };
            for (from, to) in [(60., -60.), (-60., 60.)] {
                let from = side(from).with_y(mesh.walkable_height_near(side(from), centre.0.y).unwrap_or(centre.0.y));
                mesh.close(Gates::Fortress, Vec::new());
                let open = gets_through(&mesh, from, side(to));
                mesh.close(Gates::Fortress, vec![place.door().unwrap()]);
                let closed = !gets_through(&mesh, from, side(to));
                if !open || !closed {
                    wrong.push(format!("{id}: gate {} open {open} closed {closed}", place.id));
                }
            }
            mesh.close(Gates::Fortress, Vec::new());
        }

        // Each pulley moves a gate of its own, next to it.
        let pulleys: Vec<_> = WorldData::characters()
            .iter()
            .filter(|one| catalog::of_pulley(&one.common.id).is_some_and(|there| there.id == id))
            .flat_map(|one| people.positions_of(one.common.ref_id))
            .map(|one| Position::new(LocalPosition(one.region.into(), Vector3::new(one.x, one.y, one.z)).to_global(), Heading(0.)))
            .collect();
        let moved: BTreeSet<_> = pulleys.iter().filter_map(|pulley| gate_near(pulley, id)).collect();
        if moved.len() != pulleys.len() || pulleys.is_empty() {
            wrong.push(format!("{id}: {} pulleys for the gates {moved:?}", pulleys.len()));
        }
        println!("{id}: {arrivals} arrivals, {} pulleys, gates {moved:?}", pulleys.len());

        // Its people stand where the server looks for them.
        let stands = |npc: u32| people.positions_of(npc).map(|one| catalog::at(one.region.into()).map(|there| there.id)).collect::<Vec<_>>();
        for (npc, inside) in [(fortress.official, false), (fortress.aide_for_test(), true), (fortress.smith_for_test(), true)] {
            let found = stands(npc);
            if found.is_empty() || found.iter().any(|there| *there != inside.then_some(id)) {
                wrong.push(format!("{id}: {npc} stands in {found:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

fn fortress_of(gate: u16) -> Option<u32> {
    FORTRESSES.iter().find(|one| one.has_gate_for_test(gate)).map(|one| one.id)
}

/// Nobody gets onto a camp, a heart or a tower, so its edge has to be within reach from every side.
#[test]
fn what_nobody_can_enter_is_hit_from_every_side_of_its_edge() {
    let closed = |place: &&Place| matches!(place.kind, Kind::Camp | Kind::Heart | Kind::Tower);
    for place in FORTRESSES.iter().flat_map(|one| places(one.id)).filter(closed) {
        let structure = StructureBundle::new(place, place.ref_id, 1, Health::new(1_000)).structure;
        let (door, centre) = (place.door().unwrap(), place.stand());
        for (way, angle) in ways() {
            let edge = door.nearest(GlobalLocation(centre.location().0 + way * 1000.));
            let stand = GlobalLocation(edge.0 + way * 5.);
            let from = Position::new(stand.with_y(centre.position().0.y), centre.rotation());
            let gap = cgmath::MetricSpace::distance(stand.0, structure.aim(&from, &centre).0);
            assert!((0. ..=5.1).contains(&gap), "{} {angle}: {gap}", place.id);
        }
    }
}

/// The client offers a place for a camp or a barricade within 195 units of its centre (00900303).
/// Nobody gets onto the place of a camp, so all of its edge has to be closer than that. A barricade
/// is a wall of up to 500 units. It is put up from the middle.
#[test]
fn every_building_site_is_offered_to_a_builder_beside_it() {
    for place in FORTRESSES.iter().flat_map(|one| places(one.id)).filter(|place| place.kind.is_put_up()) {
        let (door, centre) = (place.door().unwrap(), place.stand().location());
        let gaps: Vec<_> = ways().map(|(way, _)| {
            let stand = door.nearest(GlobalLocation(centre.0 + way * 1000.)).0 + way * 5.;
            cgmath::MetricSpace::distance(stand, centre.0)
        }).collect();
        let near = gaps.iter().filter(|gap| **gap < 195.).count();
        assert!(near == gaps.len() || (place.kind == Kind::Barricade && near > 0), "{}: {gaps:?}", place.id);
    }
}

fn ways() -> impl Iterator<Item = (cgmath::Vector2<f32>, f32)> {
    (0..64).map(|turn| turn as f32 * std::f32::consts::TAU / 64.).map(|angle| (cgmath::Vector2::new(angle.cos(), angle.sin()), angle))
}

/// All places of kind 1 in `eventzonedata.txt`, except the defensive position 107 of Jangan. It has no
/// place in the files of the client.
#[test]
fn the_places_that_let_nobody_in_are_complete() {
    let count = |fortress, kind| rows().iter().filter(|row| row.fortress == fortress && row.kind == kind).count();
    let kinds = [Kind::Heart, Kind::Tower, Kind::Position, Kind::Camp];
    assert_eq!([1, 6, 3, 4].map(|fortress| kinds.map(|kind| count(fortress, kind))), [
        [1, 3, 17, 10], [1, 2, 14, 8], [1, 3, 16, 8], [1, 3, 20, 8],
    ]);
    assert_eq!(closed_places().len(), 116);
    // Nothing stands on a defensive position, so nobody builds, repairs or upgrades there.
    assert!(FORTRESSES.iter().flat_map(|one| places(one.id)).all(|place| place.kind != Kind::Position));
}

/// The ground around these places in the client's own walking mesh.
fn mesh_around(around: &[&Place]) -> Navmesh {
    let regions = around.iter().flat_map(|place| place.stand().location().region().with_grid_neighbours());
    let near: HashSet<u16> = regions.map(|region| region.id()).collect();
    let data = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_DATA_PK2").unwrap(), "169841").unwrap();
    let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&data, |region| near.contains(&region.id()));
    Navmesh::from(mesh.unwrap())
}

/// What the client does without the zones.
fn bare_stride(mesh: &Navmesh, from: GlobalPosition, to: GlobalLocation) -> Stride {
    let bare: &silkroad_navmesh::GlobalNavmesh = mesh;
    let local = from.to_local();
    let origin = silkroad_game_base::LocalLocation(local.0, cgmath::Vector2::new(0., 0.)).to_global();
    bare.player_stride(local.0, (local.1.x, local.1.y, local.1.z), (to.0.x - origin.0.x, to.0.y - origin.0.y))
}

/// The squares in our table are the marked ones in the walking mesh of the client, all around. Some
/// marks are called `event`, those of larger models have the name of the place, like
/// `structure_pos_bj_fort_stone_01_r180`. The client finds the row by both (010C1650).
#[test]
#[ignore = "set SILKROAD_DATA_PK2 to a local 1.696 archive"]
fn every_closed_place_is_where_the_map_marks_it() {
    let closed: Vec<_> = rows().iter().filter(|row| row.lets_nobody_in()).collect();
    let mesh = mesh_around(&closed);
    let mut wrong = Vec::new();
    for place in closed {
        let door = place.door().unwrap();
        let centre = place.at.to_global();
        let marked = |at: GlobalLocation| {
            let local = at.to_local();
            let named = |name: &str| {
                let name = name.to_ascii_lowercase();
                name == "event" || ["_defensive_", "_fort_stone_", "_guard_tower_"].iter().any(|part| name.contains(part))
            };
            mesh.zones(local.0).iter().any(|zone| named(&zone.name) && zone.contains(local.1.x, centre.0.y, local.1.y))
        };
        for (way, angle) in ways() {
            let edge = door.nearest(GlobalLocation(centre.to_location().0 + way * 1000.));
            let inward = cgmath::InnerSpace::normalize(centre.to_location().0 - edge.0);
            let at = |far: f32| GlobalLocation(edge.0 + inward * far);
            let stands = |far: f32| at(far).with_y(centre.0.y);
            let mut check = |fits: bool, what: &str| if !fits { wrong.push(format!("{} {angle}: {what}", place.id)) };
            // Some lie across two regions, and each of them has the whole square.
            check(marked(at(1.)) && mesh.is_closed_place(stands(1.)), "inside");
            check(!marked(at(-1.)) && !mesh.is_closed_place(stands(-1.)), "outside");
            check(mesh.player_stride(stands(-3.), at(3.)) == Stride::Blocked, "in");
            check(mesh.player_stride(stands(3.), at(-3.)) == bare_stride(&mesh, stands(3.), at(-3.)), "out");
        }
    }
    assert!(wrong.is_empty(), "{} {wrong:#?}", wrong.len());
}

/// The client asks only who walks onto the marked triangles themselves. A way below or above stays open.
#[test]
#[ignore = "set SILKROAD_DATA_PK2 to a local 1.696 archive"]
fn a_way_on_another_floor_of_a_closed_place_stays_open() {
    let closed: Vec<_> = rows().iter().filter(|row| row.lets_nobody_in()).collect();
    let mesh = mesh_around(&closed);
    let (mut wrong, mut stopped, mut other) = (Vec::new(), 0, 0);
    for place in closed {
        let door = place.door().unwrap();
        let centre = place.at.to_global();
        for (way, angle) in ways() {
            let edge = door.nearest(GlobalLocation(centre.to_location().0 + way * 1000.));
            let inward = cgmath::InnerSpace::normalize(centre.to_location().0 - edge.0);
            let (outside, inside) = (GlobalLocation(edge.0 - inward * 3.), GlobalLocation(edge.0 + inward * 3.));
            let floors = (-8..=8).filter_map(|floor| mesh.walkable_height_near(outside, centre.0.y + floor as f32 * 20.));
            let mut floors: Vec<_> = floors.chain(mesh.ground_height(outside)).collect();
            floors.sort_by(f32::total_cmp);
            floors.dedup_by(|a, b| (*a - *b).abs() < 1.);
            // Nobody stands on the terrain just below a floor.
            let covered = |y: f32| floors.iter().any(|floor| (1. ..20.).contains(&(floor - y)));
            for &y in floors.iter().filter(|y| !covered(**y)) {
                // In short steps, because each region has its own mesh and some places touch a border.
                let mut here = outside.with_y(y);
                let mut bare = Stride::Unknown;
                for part in 1..=60 {
                    let next = GlobalLocation(outside.0 + inward * (part as f32 * 0.1));
                    bare = bare_stride(&mesh, here, next);
                    let height = match bare {
                        Stride::Blocked => break,
                        Stride::Object(height) => Some(height),
                        Stride::Ground | Stride::Unknown => mesh.ground_height(next),
                    };
                    here = next.with_y(height.unwrap_or(here.0.y));
                }
                // The marked triangles lie up to 9 units above or below the place in the table.
                let onto_it = matches!(bare, Stride::Object(height) if (height - centre.0.y).abs() < 10.);
                let ours = mesh.player_stride(outside.with_y(y), inside);
                match (bare, onto_it) {
                    (Stride::Blocked, _) => continue,
                    (_, true) => stopped += 1,
                    _ => other += 1,
                }
                if (ours == Stride::Blocked) != onto_it {
                    wrong.push(format!("{} {:?} {angle}: at {y} for {}: {bare:?} {ours:?}", place.id, place.kind, centre.0.y));
                }
            }
        }
    }
    println!("{stopped} stopped, {other} on another floor");
    assert!(wrong.is_empty() && stopped > 5_000, "{} {wrong:#?}", wrong.len());
}

/// People walk up to every heart and every tower on the shipped map, near enough for a sword.
#[test]
#[ignore = "set SILKROAD_DATA_PK2 to a local 1.696 archive"]
fn a_sword_reaches_every_heart_and_every_tower_on_the_shipped_map() {
    let targets: Vec<_> = rows().iter().filter(|row| matches!(row.kind, Kind::Heart | Kind::Tower)).collect();
    let mesh = mesh_around(&targets);
    for place in targets {
        let structure = StructureBundle::new(place, place.ref_id, 1, Health::new(1_000)).structure;
        let centre = place.stand();
        let near = ways().step_by(4).filter(|(way, _)| {
            let start = GlobalLocation(centre.location().0 + way * 200.);
            let Some(height) = mesh.walkable_height_near(start, centre.position().0.y) else { return false };
            let mut here = start.with_y(height);
            for _ in 0..200 {
                let next = GlobalLocation(here.to_location().0 - way * 1.);
                let height = match mesh.player_stride(here, next) {
                    Stride::Blocked => break,
                    Stride::Object(height) => Some(height),
                    Stride::Ground => mesh.ground_height(next),
                    Stride::Unknown => mesh.height_for(next),
                };
                here = next.with_y(height.unwrap_or(here.0.y));
            }
            let from = Position::new(here, centre.rotation());
            assert!(!mesh.is_closed_place(here), "{}", place.id);
            cgmath::MetricSpace::distance(here.to_location().0, structure.aim(&from, &centre).0) <= 5.
        });
        let near = near.count();
        println!("{} {:?}: {near} of 16", place.id, place.kind);
        assert!(near >= 4, "{} {near}", place.id);
    }
}
