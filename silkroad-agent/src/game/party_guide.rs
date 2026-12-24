//! The party's location pin and the member list of the Reverse Return window.
//! Both use the switch `party-extras`. See docs/systems/party-guide.md.
use super::party::Parties;
use crate::chat::limits::Throttle;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::{GameEntity, Health};
use crate::config::GameConfig;
use crate::ext::Navmesh;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use silkroad_game_base::SpawningState;
use silkroad_protocol::party_guide::*;
use std::time::Duration;

/// The client drops this code without showing it (00DC1CB0).
const REFUSED: u16 = 0;
/// Largest coordinate inside a region that is passed on. Dungeon regions are
/// larger than the 1920 of a field region. Local choice.
const COORDINATE_LIMIT: f32 = 100_000.;

pub(super) fn install(app: &mut App) {
    app.add_message::<PlayerInputEvent<MapPin>>()
        .add_message::<PlayerInputEvent<ReversePartyRequest>>()
        .add_systems(
            Update,
            (share_pin, list_members)
                .after(super::party::refresh)
                .run_if(|config: Res<GameConfig>| config.systems.party_extras),
        );
}

/// A burst of five pins, then one every second. Local choice.
struct PinRate(Throttle);

impl Default for PinRate {
    fn default() -> Self {
        PinRate(Throttle::new(5, Duration::from_secs(1)))
    }
}

fn share_pin(
    mut pins: MessageReader<PlayerInputEvent<MapPin>>,
    players: Query<(&Client, &Player)>,
    parties: Res<Parties>,
    time: Res<Time>,
    mut rate: Local<PinRate>,
) {
    for pin in pins.read() {
        let Ok((client, player)) = players.get(pin.player) else {
            continue;
        };
        let MapPin { region, position } = pin.input;
        let valid = region != 0 && position.iter().all(|value| value.is_finite() && value.abs() <= COORDINATE_LIMIT);
        let Some(members) = parties.members(pin.player).filter(|_| valid && rate.0.allow(player.user.id, time.elapsed()))
        else {
            client.send(MapPinResponse::Failure { code: REFUSED });
            continue;
        };
        for (member, _) in members.iter().filter(|&&member| member != pin.player).filter_map(|&member| players.get(member).ok()) {
            member.send(MapPinUpdate::Shown { region, position });
        }
        client.send(MapPinResponse::Success);
    }
}

/// The scroll itself checks the chosen member again when it is used.
fn list_members(
    mut requests: MessageReader<PlayerInputEvent<ReversePartyRequest>>,
    players: Query<(&Client, &Player, &GameEntity, &Position, &Health)>,
    parties: Res<Parties>,
    navmesh: Res<Navmesh>,
    settings: Res<GameConfig>,
) {
    for request in requests.read() {
        let Ok((client, ..)) = players.get(request.player) else {
            continue;
        };
        let members = parties
            .members(request.player)
            .into_iter()
            .flatten()
            .filter(|&&member| member != request.player)
            .filter_map(|&member| players.get(member).ok())
            .map(|(_, player, object, position, health)| {
                let region = position.as_protocol().region;
                let open = !health.is_dead()
                    && player.character.state == SpawningState::Finished
                    && super::reverse::allowed(position, &navmesh)
                    && !settings.disabled_regions.contains(&region);
                ReversePartyMember { uid: object.unique_id, region, available: open.into() }
            })
            .collect();
        client.send(ReversePartyList::Success { members });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::fixture::{join, received};
    use silkroad_definitions::Region;
    use silkroad_game_base::{Heading, LocalPosition};
    use skrillax_server::DetachedPeer;

    const PIN: MapPin = MapPin { region: 25000, position: [1., 2., 3.] };

    fn app() -> (App, Vec<(Entity, DetachedPeer)>) {
        let mut config = GameConfig::default();
        config.systems.party_extras = true;
        let mut app = App::new();
        app.insert_resource(config)
            .init_resource::<Time>()
            .insert_resource(Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()));
        install(&mut app);
        let players: Vec<_> = (1..=4)
            .map(|id| {
                let (entity, peer) = join(&mut app, id, &format!("P{id}"));
                let place = LocalPosition(Region::from(25000), cgmath::Vector3::new(100., 0., 100.));
                app.world_mut().entity_mut(entity).insert((
                    GameEntity { unique_id: 100 + id, ref_id: 1907 },
                    Position::new(place.to_global(), Heading::from(0u16)),
                    Health::new(100),
                ));
                (entity, peer)
            })
            .collect();
        // The fourth player is a stranger.
        let party: Vec<_> = players[..3].iter().map(|(entity, _)| *entity).collect();
        app.insert_resource(Parties::for_test(&party, 0));
        (app, players)
    }

    fn pin(app: &mut App, from: Entity, pin: MapPin) {
        app.world_mut().write_message(PlayerInputEvent::new(from, pin));
        app.update();
    }

    #[test]
    fn a_pin_reaches_the_other_members_only() {
        let (mut app, players) = app();
        pin(&mut app, players[1].0, PIN);
        let shown = MapPinUpdate::Shown { region: 25000, position: [1., 2., 3.] };
        assert_eq!(received::<MapPinUpdate>(&players[0].1), [shown]);
        assert_eq!(received::<MapPinUpdate>(&players[2].1), [shown]);
        assert!(received::<MapPinUpdate>(&players[3].1).is_empty());
        assert_eq!(received::<MapPinResponse>(&players[1].1), [MapPinResponse::Success]);
    }

    #[test]
    fn strangers_bad_numbers_and_floods_are_refused() {
        let (mut app, players) = app();
        let refused = MapPinResponse::Failure { code: REFUSED };
        pin(&mut app, players[3].0, PIN);
        assert_eq!(received::<MapPinResponse>(&players[3].1), [refused]);
        for bad in [f32::NAN, f32::INFINITY, -2e6] {
            pin(&mut app, players[0].0, MapPin { region: 25000, position: [bad, 0., 0.] });
        }
        pin(&mut app, players[0].0, MapPin { region: 0, ..PIN });
        assert_eq!(received::<MapPinResponse>(&players[0].1), [refused; 4]);
        assert!(received::<MapPinUpdate>(&players[1].1).is_empty());
        for _ in 0..8 {
            pin(&mut app, players[0].0, PIN);
        }
        assert_eq!(received::<MapPinUpdate>(&players[1].1).len(), 5);
    }

    #[test]
    fn the_reverse_return_list_names_the_other_members() {
        let (mut app, players) = app();
        let ask = |app: &mut App, who: usize| {
            app.world_mut().write_message(PlayerInputEvent::new(players[who].0, ReversePartyRequest));
            app.update();
            received::<ReversePartyList>(&players[who].1)
        };
        // The empty test map has no walkable region, so nobody can be reached.
        let row = |uid| ReversePartyMember { uid, region: 25000, available: 0 };
        assert_eq!(ask(&mut app, 0), [ReversePartyList::Success { members: vec![row(102), row(103)] }]);
        assert_eq!(ask(&mut app, 3), [ReversePartyList::Success { members: vec![] }]);
        app.world_mut().resource_mut::<GameConfig>().systems.party_extras = false;
        assert!(ask(&mut app, 0).is_empty());
        pin(&mut app, players[0].0, PIN);
        assert!(received::<MapPinUpdate>(&players[1].1).is_empty());
    }
}
