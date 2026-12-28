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

/// No fortress has a gate or a barricade without a body.
#[test]
fn everything_that_closes_a_way_has_a_body() {
    for fortress in &FORTRESSES {
        for place in places(fortress.id) {
            let closes = matches!(place.kind, Kind::Gate | Kind::Barricade);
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
