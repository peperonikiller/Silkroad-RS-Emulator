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

/// No fortress has a gate, a barricade or a camp without a body.
#[test]
fn everything_that_closes_a_way_has_a_body() {
    for fortress in &FORTRESSES {
        for place in places(fortress.id) {
            let closes = matches!(place.kind, Kind::Gate | Kind::Barricade | Kind::Camp);
            assert_eq!(place.door().is_some(), closes, "{} {}", fortress.id, place.id);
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
            if mesh.trapped(place.position()) || mesh.height_for(place.location()).is_none() {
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

/// Nobody gets onto the square of a camp, so its edge has to be within reach from every side.
#[test]
fn a_camp_is_hit_from_every_side_of_its_edge() {
    for place in FORTRESSES.iter().flat_map(|one| places(one.id)).filter(|place| place.kind == Kind::Camp) {
        let camp = StructureBundle::new(place, place.ref_id, 1, Health::new(1_000)).structure;
        let (door, centre) = (place.door().unwrap(), place.stand());
        for turn in 0..64 {
            let angle = turn as f32 * std::f32::consts::TAU / 64.;
            let way = cgmath::Vector2::new(angle.cos(), angle.sin());
            let edge = door.nearest(GlobalLocation(centre.location().0 + way * 1000.));
            let stand = GlobalLocation(edge.0 + way * 5.);
            let from = Position::new(stand.with_y(centre.position().0.y), centre.rotation());
            let gap = cgmath::MetricSpace::distance(stand.0, camp.aim(&from, &centre).0) - camp.bulk();
            assert!((0. ..=5.1).contains(&gap), "{} {angle}: {gap}", place.id);
        }
    }
}

/// The squares in our table are the marked ones in the walking mesh of the client, all around.
#[test]
#[ignore = "set SILKROAD_DATA_PK2 to a local 1.696 archive"]
fn every_camp_place_is_closed_where_the_map_marks_it() {
    let camps: Vec<_> =
        FORTRESSES.iter().flat_map(|one| places(one.id)).filter(|place| place.kind == Kind::Camp).collect();
    assert_eq!(camps.len(), 34);
    let near: HashSet<u16> = camps
        .iter()
        .flat_map(|camp| camp.stand().location().region().with_grid_neighbours())
        .map(|region| region.id())
        .collect();
    let data = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_DATA_PK2").unwrap(), "169841").unwrap();
    let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&data, |region| near.contains(&region.id()));
    let mesh = Navmesh::from(mesh.unwrap());
    for camp in camps {
        let door = camp.door().unwrap();
        let centre = camp.at.to_global();
        let marked = |place: GlobalLocation| {
            let local = place.to_local();
            mesh.zones(local.0).iter().any(|zone| zone.name == "event" && zone.contains(local.1.x, centre.0.y, local.1.y))
        };
        for turn in 0..64 {
            let angle = turn as f32 * std::f32::consts::TAU / 64.;
            let way = cgmath::Vector2::new(angle.cos(), angle.sin());
            let edge = door.nearest(GlobalLocation(centre.to_location().0 + way * 1000.));
            let inward = cgmath::InnerSpace::normalize(centre.to_location().0 - edge.0);
            let at = |far: f32| GlobalLocation(edge.0 + inward * far);
            // Some lie across two regions, and each of them has the whole square.
            assert!(marked(at(1.)) && mesh.is_camp_place(at(1.)), "{} {angle}: inside", camp.id);
            assert!(!marked(at(-1.)) && !mesh.is_camp_place(at(-1.)), "{} {angle}: outside", camp.id);
            let (inside, outside) = (at(3.).with_y(centre.0.y), at(-3.).with_y(centre.0.y));
            assert_eq!(mesh.player_stride(outside, at(3.)), Stride::Blocked, "{} {angle}: in", camp.id);
            assert_ne!(mesh.player_stride(inside, at(-3.)), Stride::Blocked, "{} {angle}: out", camp.id);
        }
    }
}
