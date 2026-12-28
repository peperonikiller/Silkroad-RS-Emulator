//! Jangan to Donwhang via the eastern ferry. Global coordinates in decimetres.
//! Land segments were selected by navigation search and are checked again at each departure.
use cgmath::Vector2;
use silkroad_game_base::GlobalLocation;
const ROAD: [&[(f32, f32)]; 2] = [
    &[
        (324132.0, 186807.0),
        (323522.5, 186247.5),
        (323522.5, 185867.5),
        (322762.5, 185772.5),
        (322002.5, 185772.5),
        (321242.5, 185772.5),
        (320482.5, 185772.5),
        (319722.5, 185772.5),
        (318962.5, 185392.5),
        (318392.5, 184822.5),
        (317822.5, 184252.5),
        (317252.5, 183682.5),
        (317062.5, 183492.5),
        (316302.5, 183492.5),
        (315542.5, 183492.5),
        (314782.5, 183492.5),
        (314022.5, 183397.5),
        (313262.5, 183397.5),
        (312502.5, 183397.5),
        (311742.5, 183397.5),
        (310982.5, 183397.5),
        (310222.5, 183397.5),
        (309557.5, 183017.5),
        (308987.5, 182447.5),
        (308322.5, 182067.5),
        (307562.5, 181877.5),
        (307277.5, 181687.5),
        (306707.5, 182162.5),
        (306707.5, 182637.5),
        (306897.5, 183397.5),
        (307277.5, 183967.5),
        (307752.5, 184632.5),
        (308227.5, 185297.5),
        (308512.5, 185677.5),
        (309082.5, 186247.5),
        (309367.5, 187007.5),
        (309680.0, 187700.0),
    ],
    &[
        (309756.0, 193482.0),
        (308987.5, 193467.5),
        (308227.5, 193467.5),
        (307467.5, 193467.5),
        (306707.5, 193467.5),
        (305947.5, 193467.5),
        (305187.5, 193467.5),
        (304427.5, 193467.5),
        (303667.5, 193467.5),
        (302907.5, 193467.5),
        (302147.5, 193562.5),
        (301482.5, 194037.5),
        (301292.5, 194322.5),
        (300722.5, 194607.5),
        (299962.5, 194607.5),
        (299202.5, 194702.5),
        (299107.5, 194797.5),
        (298347.5, 194797.5),
        (297587.5, 195082.5),
        (296827.5, 195272.5),
        (296067.5, 195557.5),
        (295307.5, 195842.5),
        (294737.5, 195842.5),
        (294642.5, 195937.5),
        (294642.5, 196127.5),
        (294340.0, 196227.0),
    ],
];
pub(super) fn point(leg: i16, index: i16) -> Option<GlobalLocation> {
    let &(x, z) = ROAD.get(leg as usize)?.get(index as usize)?;
    Some(GlobalLocation(Vector2::new(x, z)))
}

// Extra steering points stay between persisted checkpoints. Keeping their numbers
// stable lets a live convoy resume on either build, including on the ferry leg.
pub(super) fn destination(leg: i16, current: i16, passed_bend: bool) -> Option<(GlobalLocation, bool)> {
    if !passed_bend {
        let bend = match (leg, current) {
            (0, 23) => Some((308704.63, 182170.67)),
            (0, 26) => Some((306928.5, 181848.0)),
            (0, 29) => Some((307004.0, 183738.0)),
            (0, 32) => Some((308290.0, 185547.5)),
            (1, 19) => Some((296412.5, 195321.5)),
            _ => None,
        };
        if let Some((x, z)) = bend {
            return Some((GlobalLocation(Vector2::new(x, z)), true));
        }
    }
    point(leg, current.checked_add(1)?).map(|p| (p, false))
}

#[test]
fn north_tiger_bend_keeps_checkpoint_ids() {
    let (bend, temporary) = destination(0, 32, false).unwrap();
    assert!(temporary);
    assert_eq!(bend.0, Vector2::new(308290.0, 185547.5));
    let (next, temporary) = destination(0, 32, true).unwrap();
    assert!(!temporary);
    assert_eq!(next.0, point(0, 33).unwrap().0);
    assert!(destination(0, 36, false).is_none());
    assert!(destination(1, 25, false).is_none());
}

#[test]
#[ignore = "requires local Data.pk2"]
fn caravan_route_check() {
    use crate::ext::Navmesh;
    let data = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_DATA_PK2").unwrap(),
        crate::world::BLOWFISH_KEY,
    )
    .unwrap();
    let nav = Navmesh::from(
        silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&data, |r| {
            let id = u16::from(r);
            (149..=172).contains(&(id % 256)) && (88..=106).contains(&(id / 256))
        })
        .unwrap(),
    );
    use super::*;
    use crate::agent::state::{MovementTarget, Moving, StateTransitionEvent};
    use crate::game::contest::Side;
    let mut app = App::new();
    app.insert_resource(nav)
        .insert_resource(GameConfig::default())
        .insert_resource(Time::<()>::default())
        .add_message::<StateTransitionEvent>()
        .add_systems(Update, crate::agent::system::movement);
    #[cfg(feature = "riding-horses")]
    app.init_resource::<crate::game::mounts::Rides>();
    let mut friends = Contests::default();
    let mut foes = Contests::default();
    friends.join(Side {
        kind: ContestKind::Job,
        id: 0,
        side: 1,
    });
    foes.join(Side {
        kind: ContestKind::Job,
        id: 0,
        side: 2,
    });
    // Long steps alone miss the cumulative rounding at 128 Hz near North Tiger.
    for micros in [200_000, 7_812, 8_300, 9_000, 11_000, 0] {
        for leg in 0..=1 {
            let nav = app.world().resource::<Navmesh>();
            let start = point(leg, 0).unwrap();
            let mut pos = start.with_y(nav.walkable_height(start).unwrap());
            let e = app
                .world_mut()
                .spawn((
                    Position::new(pos, Heading(0.)),
                    Agent::new(24., 36., 100.),
                    MovementState::default_monster(),
                    Monster {
                        target: None,
                        rarity: EntityRarity::new(false, EntityRarityType::Normal),
                    },
                    Convoy {
                        id: 1,
                        side: 1,
                        leg,
                        point: 0,
                        stopped: false,
                        passed_bend: false,
                        retry_at: Duration::ZERO,
                    },
                ))
                .id();
            let mut exposed = false;
            let mut index = 0;
            let mut passed = false;
            while let Some((next, bend)) = destination(leg, index, passed) {
                let nav = app.world().resource::<Navmesh>();
                pos = next.with_y(
                    nav.raider_walk(pos, next, |_| true)
                        .unwrap_or_else(|| panic!("leg {leg} point {index}")),
                );
                assert!(nav.walkable_height(next).is_some());
                app.world_mut()
                    .entity_mut(e)
                    .insert(Moving::new(MovementTarget::Location(pos)));
                for frame in 0..6000 {
                    let dt = if micros == 0 {
                        [7813, 8200, 9700, 12300, 16000][frame % 5]
                    } else {
                        micros
                    };
                    app.world_mut()
                        .resource_mut::<Time>()
                        .advance_by(Duration::from_micros(dt));
                    app.update();
                    if app.world().get::<Moving>(e).is_none() {
                        break;
                    }
                }
                let actual = app.world().get::<Position>(e).unwrap();
                assert!(
                    actual.location().0.distance(next.0) < 2.,
                    "leg {leg} after {index}, dt={micros}us, stopped at {:?}",
                    actual.position().0
                );
                let c = app.world().get::<Convoy>(e).unwrap();
                assert!(!c.raidable(actual, Some(&friends)));
                assert!(!c.raidable(actual, None));
                let open = !is_town(actual.location().region());
                assert_eq!(c.raidable(actual, Some(&foes)), open);
                exposed |= open;
                pos = actual.position();
                passed = bend;
                if !bend {
                    index += 1;
                }
            }
            assert_eq!(index as usize + 1, ROAD[leg as usize].len());
            assert!(exposed);
            app.world_mut().despawn(e);
        }
    }
}
