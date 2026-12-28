//! What a client never got must not leave its view with a message either.
use super::*;
use crate::agent::component::Agent;
use crate::game::companions::tests::place;
use bevy::ecs::system::RunSystemOnce;
use silkroad_game_base::SpawningState;
use skrillax_server::Connection;

fn thing(app: &mut App, uid: u32) -> EntityReference {
    let body = GameEntity { ref_id: 24149, unique_id: uid };
    EntityReference(app.world_mut().spawn((body, place(0.0), Agent::default())).id(), body)
}

#[test]
fn only_what_was_announced_is_taken_away_again() {
    let mut app = App::new();
    app.init_resource::<crate::chat::guild_extras::Plates>()
        .init_resource::<crate::chat::guild::Directory>()
        .init_resource::<crate::game::party::Parties>();
    let (known, lost) = (thing(&mut app, 11), thing(&mut app, 12));
    let mut view = Visibility::with_radius(500.0);
    view.removed_entities = vec![known, lost];
    view.unannounced.insert(lost);
    let (connection, peer) = Connection::detached();
    let mut player = Player::for_test("Somebody");
    player.character.state = SpawningState::Finished;
    let body = GameEntity { ref_id: 1907, unique_id: 1 };
    let viewer = app.world_mut().spawn((Client(connection), player, body, place(0.0), view)).id();
    let gone = |app: &mut App| {
        app.world_mut().run_system_once(player_visibility_update).unwrap();
        let mut ids = Vec::new();
        while let Some(packet) = peer.sent() {
            if let Some(group) = packet.as_packet::<GroupEntitySpawnData>() {
                ids.extend(group.content.iter().filter_map(|entry| match entry {
                    GroupSpawnDataContent::Despawn { id } => Some(*id),
                    _ => None,
                }));
            }
        }
        ids
    };
    assert_eq!(gone(&mut app), [11]);
    // The next time it may be announced.
    let mut view = app.world_mut().get_mut::<Visibility>(viewer).unwrap();
    assert!(view.unannounced.is_empty());
    view.removed_entities.push(lost);
    assert_eq!(gone(&mut app), [12]);
}
