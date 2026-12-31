use crate::comp::net::Client;
use crate::comp::player::StatPoints;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use silkroad_protocol::world::{IncreaseInt, IncreaseIntResponse, IncreaseStr, IncreaseStrResponse};

pub(crate) fn increase_stats_int(
    mut query: Query<(&mut StatPoints, &Client)>,
    mut reader: MessageReader<PlayerInputEvent<IncreaseInt>>,
) {
    for event in reader.read() {
        let Ok((mut stat_points, client)) = query.get_mut(event.player) else {
            continue;
        };
        if stat_points.remaining_points() == 0 {
            client.send(IncreaseIntResponse::Failure(0));
            continue;
        }
        stat_points.spend_int();
        client.send(IncreaseIntResponse::Success);
    }
}

pub(crate) fn increase_stats_str(
    mut query: Query<(&mut StatPoints, &Client)>,
    mut reader: MessageReader<PlayerInputEvent<IncreaseStr>>,
) {
    for event in reader.read() {
        let Ok((mut stat_points, client)) = query.get_mut(event.player) else {
            continue;
        };
        if stat_points.remaining_points() == 0 {
            client.send(IncreaseStrResponse::Failure(0));
            continue;
        }
        stat_points.spend_str();
        client.send(IncreaseStrResponse::Success);
    }
}

#[test]
fn manual_allocation_spends_the_last_level_up_point_once() {
    use crate::comp::{exp::Leveled, Health, Mana};
    use crate::game::exp::update_max_hp_mp_on_stat_change;

    let mut app = App::new();
    app.add_message::<PlayerInputEvent<IncreaseStr>>()
        .add_message::<PlayerInputEvent<IncreaseInt>>()
        .add_systems(
            Update,
            (
                increase_stats_str,
                increase_stats_int,
                update_max_hp_mp_on_stat_change
                    .after(increase_stats_str)
                    .after(increase_stats_int),
            ),
        );
    let (connection, peer) = skrillax_server::Connection::detached();
    let mut points = StatPoints::new(silkroad_game_base::Stats::default(), 0);
    points.apply_level_up();
    let id = app
        .world_mut()
        .spawn((
            Client(connection),
            points,
            Leveled::new(2, 2),
            Health::new(214),
            Mana::with_max(214),
        ))
        .id();
    let check = |app: &App, expected| {
        let entity = app.world().entity(id);
        let points = entity.get::<StatPoints>().unwrap();
        let hp = entity.get::<Health>().unwrap().max_health;
        let mp = entity.get::<Mana>().unwrap().max_mana;
        let stats = points.stats();
        assert_eq!(
            (
                stats.strength(),
                stats.intelligence(),
                points.remaining_points(),
                hp,
                mp
            ),
            expected
        );
    };
    app.update();
    check(&app, (21, 21, 3, 214, 214));

    app.world_mut().write_message(PlayerInputEvent::new(id, IncreaseStr));
    app.update();
    assert!(matches!(
        peer.sent().unwrap().as_packet(),
        Some(IncreaseStrResponse::Success)
    ));
    check(&app, (22, 21, 2, 224, 214));

    app.world_mut().write_message(PlayerInputEvent::new(id, IncreaseInt));
    app.update();
    assert!(matches!(
        peer.sent().unwrap().as_packet(),
        Some(IncreaseIntResponse::Success)
    ));
    check(&app, (22, 22, 1, 224, 224));

    // Two clicks in one tick with only one point available.
    for _ in 0..2 {
        app.world_mut().write_message(PlayerInputEvent::new(id, IncreaseStr));
    }
    app.update();
    assert!(matches!(
        peer.sent().unwrap().as_packet(),
        Some(IncreaseStrResponse::Success)
    ));
    assert!(matches!(
        peer.sent().unwrap().as_packet(),
        Some(IncreaseStrResponse::Failure(_))
    ));
    check(&app, (23, 22, 0, 234, 224));

    app.world_mut().write_message(PlayerInputEvent::new(id, IncreaseInt));
    app.update();
    assert!(matches!(
        peer.sent().unwrap().as_packet(),
        Some(IncreaseIntResponse::Failure(_))
    ));
    assert!(peer.sent().is_none());
    check(&app, (23, 22, 0, 234, 224));
}
