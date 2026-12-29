use super::*;
use crate::game::mounts::Rides;
use silkroad_protocol::combat::PerformActionUpdate;
use silkroad_protocol::guild_war::role::{DEPUTY, ENGINEER};
use silkroad_protocol::mounts::{CompanionRequest, CompanionResponse, RideRequest, RideResponse, RidingInfo};
use silkroad_protocol::movement::PlayerMovementRequest;
use silkroad_protocol::spawn::{EntityDespawn, EntitySpawn, EntityTypeSpawnData};

const SCROLL: TypeId = TypeId(3, 3, 3, 2);
const CATAPULT: &str = "COS_T_FORTRESS_CATAPULT";
const RAM: &str = "COS_T_FORTRESS_BATTERING_RAM";
const TOWER_SITE: u32 = 139;
const GATE_SITE: u32 = 141;

fn siege() -> (App, Arc<Runtime>) {
    let (mut app, runtime) = battle();
    app.init_resource::<crate::game::party::Parties>()
        .init_resource::<crate::game::pulses::Pulses>()
        .add_systems(PreUpdate, crate::game::damage::handle_damage)
        .add_systems(Last, crate::sync::synchronize_updates);
    crate::game::mounts::install(&mut app);
    begin(&mut app, known(None));
    (app, runtime)
}

fn off(site: u32, x: f32, z: f32) -> Position {
    let place = places(BANDIT).find(|place| place.id == site).unwrap().stand();
    let mut global = place.position();
    global.0.x += x;
    global.0.z += z;
    Position::new(global, silkroad_game_base::Heading(0.))
}

/// Somebody with this role and five scrolls.
fn driver(app: &mut App, id: u32, guild: u32, role: u8, scroll: &str, at: Position) -> (Entity, DetachedPeer) {
    let (player, peer) = person(app, id, Some(guild), 17488);
    let level = crate::comp::exp::Leveled::new(100, 100);
    app.world_mut().entity_mut(player).insert((at, tools(SCROLL, scroll, 0), level, Health::new(1_000)));
    app.world_mut().resource_mut::<Queue>().appoint_for_test(player, id, role);
    (player, peer)
}

/// A second player who has this one in view.
fn watcher(app: &mut App, id: u32, whom: Entity) -> (Entity, DetachedPeer) {
    let (player, peer) = person(app, id, Some(7), 17488);
    let model = *app.world().get::<GameEntity>(whom).unwrap();
    app.world_mut().get_mut::<Visibility>(player).unwrap().entities_in_radius.insert(EntityReference(whom, model));
    (player, peer)
}

fn call(app: &mut App, who: (Entity, &DetachedPeer)) -> Option<u16> {
    employ(app, who, SCROLL, vec![])
}

fn vehicle(app: &App, player: Entity) -> Option<GameEntity> {
    app.world().resource::<Rides>().engine(player)
}

fn order(app: &mut App, player: Entity, operation: u8, payload: Vec<u8>) {
    let vehicle = vehicle(app, player).unwrap().unique_id;
    app.world_mut().write_message(PlayerInputEvent::new(player, CompanionRequest { vehicle, operation, payload }));
    app.update();
}

fn attack(app: &mut App, player: Entity, site: u32) {
    let (_, target, _) = building(app, site);
    order(app, player, 2, target.to_le_bytes().to_vec());
}

fn points(app: &mut App, site: u32) -> u32 {
    let (entity, ..) = building(app, site);
    app.world().get::<Health>(entity).unwrap().current_health
}

fn strengthen(app: &mut App, site: u32) {
    let (entity, ..) = building(app, site);
    app.world_mut().entity_mut(entity).insert(Health::new(100_000));
}

fn later(app: &mut App, millis: u64) {
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(millis));
    app.update();
    app.update();
}

fn refused(peer: &DetachedPeer) -> Vec<u16> {
    let answers = received::<CompanionResponse>(peer).into_iter();
    answers.map(|answer| match answer {
        CompanionResponse::Failure { operation: 2, reason, item: None, .. } => reason,
        other => panic!("{other:?}"),
    }).collect()
}

fn spawns(peer: &DetachedPeer) -> Vec<u32> {
    received::<EntitySpawn>(peer).iter().map(|spawn| match spawn.data {
        EntityTypeSpawnData::RidingHorse { ref_id, .. } => ref_id,
        _ => panic!("no vehicle"),
    }).collect()
}

#[test]
fn only_an_engineer_of_the_attackers_gets_a_vehicle() {
    let (mut app, _runtime) = siege();
    let at = off(GATE_SITE, 0., 60.);
    let (nine, seen) = driver(&mut app, 1, 9, ENGINEER, RAM, at);
    let (deputy, d) = driver(&mut app, 2, 9, DEPUTY, RAM, at);
    let (own, o) = driver(&mut app, 3, 7, ENGINEER, RAM, at);
    let (outside, far) = driver(&mut app, 4, 9, ENGINEER, RAM, inside(FIELD));
    let (dead, x) = driver(&mut app, 5, 9, ENGINEER, RAM, at);
    let (stranger, s) = driver(&mut app, 6, 12, ENGINEER, RAM, at);
    app.world_mut().get_mut::<Health>(dead).unwrap().current_health = 0;
    app.update();
    for (player, peer, code) in [
        (deputy, &d, codes::ITEM_NO_PERMISSION),
        (own, &o, codes::ITEM_NOT_FOR_DEFENDERS),
        (dead, &x, 0x181e),
    ] {
        assert_eq!(call(&mut app, (player, peer)), Some(code));
        assert_eq!((left(&app, player), vehicle(&app, player).is_none()), (5, true));
    }
    // The war sends these two away, so they are not asked for the text.
    for (player, peer) in [(outside, &far), (stranger, &s)] {
        if app.world().get::<Recovery>(player).is_none() {
            assert!(call(&mut app, (player, peer)).is_some());
        }
        assert_eq!((left(&app, player), vehicle(&app, player).is_none()), (5, true));
    }
    assert_eq!((call(&mut app, (nine, &seen)), left(&app, nine)), (None, 4));
    assert_eq!(vehicle(&app, nine).unwrap().ref_id, 33739);
    assert_eq!((call(&mut app, (nine, &seen)), left(&app, nine)), (Some(0x185c), 4), "one at a time");

    // Two requests in one tick.
    let (twice, t) = driver(&mut app, 7, 9, ENGINEER, CATAPULT, at);
    app.update();
    received::<ItemUseResponse>(&t);
    for _ in 0..2 {
        let request = ItemUseRequest { slot: SLOT, type_id: SCROLL.to_packed_le_bytes(), extra: vec![] };
        app.world_mut().write_message(PlayerInputEvent::new(twice, request));
    }
    app.update();
    assert!(matches!(received::<ItemUseResponse>(&t)[..],
        [ItemUseResponse::Success { remaining_amount: 4, .. }, ItemUseResponse::Failure { error_code: 0x185c }]));
    assert_eq!(left(&app, twice), 4);
}

#[test]
fn without_the_switch_the_scroll_is_not_used() {
    let (mut app, _runtime) = siege();
    app.world_mut().resource_mut::<GameConfig>().systems.siege_vehicles = false;
    let (nine, _seen) = driver(&mut app, 1, 9, ENGINEER, RAM, off(GATE_SITE, 0., 60.));
    app.update();
    let request = ItemUseRequest { slot: SLOT, type_id: SCROLL.to_packed_le_bytes(), extra: vec![] };
    app.world_mut().write_message(PlayerInputEvent::new(nine, request));
    app.update();
    assert_eq!((left(&app, nine), vehicle(&app, nine).is_none()), (5, true));
}

#[test]
fn everybody_sees_the_vehicle_until_its_driver_leaves() {
    let (mut app, _runtime) = siege();
    let (nine, seen) = driver(&mut app, 1, 9, ENGINEER, CATAPULT, off(TOWER_SITE, 0., 200.));
    let (_, other) = watcher(&mut app, 2, nine);
    app.update();
    assert_eq!(call(&mut app, (nine, &seen)), None);
    let unique_id = vehicle(&app, nine).unwrap().unique_id;
    assert_eq!(spawns(&other), [33738]);
    let (_, late) = watcher(&mut app, 3, nine);
    app.update();
    let link = |peer: &DetachedPeer| received::<RideResponse>(peer).into_iter().map(|answer| match answer {
        RideResponse::Success { rider: 1, mounted, vehicle } => (mounted, vehicle),
        other => panic!("{other:?}"),
    }).collect::<Vec<_>>();
    assert_eq!(link(&late), [(true, unique_id)]);

    app.world_mut().write_message(PlayerInputEvent::new(nine, RideRequest { mounted: false, vehicle: unique_id }));
    app.update();
    assert!(vehicle(&app, nine).is_none());
    assert_eq!(link(&late), [(false, unique_id)]);

    // The next one goes with its driver.
    assert_eq!(call(&mut app, (nine, &seen)), None);
    let unique_id = vehicle(&app, nine).unwrap().unique_id;
    received::<EntityDespawn>(&other);
    app.world_mut().entity_mut(nine).despawn();
    app.update();
    let gone: Vec<_> = received::<EntityDespawn>(&other).iter().map(|gone| gone.entity_id).collect();
    assert_eq!((gone, app.world().resource::<Rides>().mounted(nine)), (vec![unique_id], false));
}

#[test]
fn the_window_of_the_driver_has_the_health_of_the_vehicle() {
    let (mut app, _runtime) = siege();
    let (nine, seen) = driver(&mut app, 1, 9, ENGINEER, RAM, off(GATE_SITE, 0., 60.));
    app.update();
    let request = ItemUseRequest { slot: SLOT, type_id: SCROLL.to_packed_le_bytes(), extra: vec![] };
    app.world_mut().write_message(PlayerInputEvent::new(nine, request));
    app.update();
    let info = received::<RidingInfo>(&seen);
    assert_eq!((info.len(), info[0].reference, info[0].hp, info[0].max_hp), (1, 33739, 886_365, 886_365));
}

#[test]
fn a_ram_breaks_gates_and_nothing_else() {
    let (mut app, _runtime) = siege();
    let (nine, seen) = driver(&mut app, 1, 9, ENGINEER, RAM, off(GATE_SITE, 0., 30.));
    app.update();
    for site in [GATE_SITE, TOWER_SITE] {
        strengthen(&mut app, site);
    }
    assert_eq!(call(&mut app, (nine, &seen)), None);
    let object = vehicle(&app, nine).unwrap();
    attack(&mut app, nine, TOWER_SITE);
    order(&mut app, nine, 2, 4_000_000u32.to_le_bytes().to_vec());
    assert_eq!(refused(&seen), [0x3006, 0x3006]);

    attack(&mut app, nine, GATE_SITE);
    app.update();
    let after = points(&mut app, GATE_SITE);
    let blow = 100_000 - after;
    assert!((11_295 * 109 / 100..=13_020 * 109 / 100).contains(&blow), "{blow}");
    let shown = received::<PerformActionUpdate>(&seen);
    assert!(matches!(shown[..], [PerformActionUpdate::Success { skill_id: 32904, source, .. }] if source == object.unique_id));
    // It loads, however often the client asks.
    for _ in 0..3 {
        attack(&mut app, nine, GATE_SITE);
    }
    assert_eq!(points(&mut app, GATE_SITE), after);
    // Then it goes on by itself, and stops when the driver steers.
    later(&mut app, 3_100);
    let second = points(&mut app, GATE_SITE);
    assert!(second < after);
    order(&mut app, nine, 1, vec![0, 0, 0, 0]);
    later(&mut app, 3_100);
    assert_eq!((points(&mut app, GATE_SITE), points(&mut app, TOWER_SITE)), (second, 100_000));

    // A gate that fell is no target.
    attack(&mut app, nine, GATE_SITE);
    destroy(&mut app, GATE_SITE);
    later(&mut app, 3_100);
    received::<PerformActionUpdate>(&seen);
    later(&mut app, 3_100);
    assert!(received::<PerformActionUpdate>(&seen).is_empty());
}

#[test]
fn a_catapult_reaches_far_and_drives_closer_if_it_has_to() {
    let (mut app, _runtime) = siege();
    let (nine, seen) = driver(&mut app, 1, 9, ENGINEER, CATAPULT, off(TOWER_SITE, 0., -400.));
    app.update();
    strengthen(&mut app, TOWER_SITE);
    assert_eq!(call(&mut app, (nine, &seen)), None);
    attack(&mut app, nine, TOWER_SITE);
    app.update();
    let after = points(&mut app, TOWER_SITE);
    assert!((6_777 * 92 / 100..=7_812 * 92 / 100).contains(&(100_000 - after)));

    *app.world_mut().get_mut::<Position>(nine).unwrap() = off(TOWER_SITE, 0., -600.);
    app.world_mut().resource_mut::<Messages<PlayerInputEvent<PlayerMovementRequest>>>().clear();
    later(&mut app, 6_100);
    let asked = app.world().resource::<Messages<PlayerInputEvent<PlayerMovementRequest>>>().len();
    assert_eq!((asked, points(&mut app, TOWER_SITE)), (1, after));
    // Nothing moves it in this test, so it gives up.
    received::<CompanionResponse>(&seen);
    later(&mut app, 2_100);
    assert_eq!(refused(&seen), [0x3007]);
}

/// Its skill reaches 400 units and every blow gets 20 more, counted from the edge of the tower,
/// which is 67 units from its centre.
#[test]
fn a_catapult_reaches_a_tower_from_beyond_its_edge() {
    for (gap, hits) in [(410., true), (430., false)] {
        let (mut app, _runtime) = siege();
        let (nine, seen) = driver(&mut app, 1, 9, ENGINEER, CATAPULT, off(TOWER_SITE, 0., -67. - gap));
        app.update();
        strengthen(&mut app, TOWER_SITE);
        assert_eq!(call(&mut app, (nine, &seen)), None);
        attack(&mut app, nine, TOWER_SITE);
        app.update();
        assert_eq!(points(&mut app, TOWER_SITE) < 100_000, hits, "{gap}");
    }
}

#[test]
fn the_vehicle_goes_when_its_driver_may_not_fight_any_more() {
    let (mut app, _runtime) = siege();
    let at = off(GATE_SITE, 0., 60.);
    let (nine, seen) = driver(&mut app, 1, 9, ENGINEER, RAM, at);
    let (ten, s) = driver(&mut app, 2, 10, ENGINEER, RAM, at);
    let (eleven, e) = driver(&mut app, 3, 11, ENGINEER, RAM, at);
    app.update();
    for who in [(nine, &seen), (ten, &s), (eleven, &e)] {
        assert_eq!(call(&mut app, who), None);
    }
    app.world_mut().resource_mut::<Queue>().appoint_for_test(ten, 2, 0);
    app.world_mut().get_mut::<Health>(eleven).unwrap().current_health = 0;
    app.update();
    assert_eq!([nine, ten, eleven].map(|player| vehicle(&app, player).is_some()), [true, false, false]);
    pass(&mut app, "22:00:00");
    app.update();
    assert!(vehicle(&app, nine).is_none(), "the war is over");
}
