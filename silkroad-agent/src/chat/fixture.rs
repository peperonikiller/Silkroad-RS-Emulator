//! Players without a socket for the chat and guild tests.
use crate::comp::{net::Client, player::Player};
use crate::game::social::Preferences;
use bevy::prelude::*;
use silkroad_agent_persistence::ServerUser;
use silkroad_game_base::{Character, Race, SpawningState, Stats};
use skrillax_server::{Connection, DetachedPeer};

/// Account and character share the given ID.
pub(crate) fn player(id: u32, name: &str) -> Player {
    Player {
        preferences: Preferences::new(0),
        timers: default(),
        user: ServerUser {
            id: id as i32,
            username: name.into(),
            permissions: default(),
            job: 0,
            premium_type: 0,
            premium_end: None,
        },
        character: Character {
            id,
            name: name.into(),
            race: Race::Chinese,
            scale: 0,
            level: 20,
            max_level: 20,
            exp: 0,
            sp: 0,
            sp_exp: 0,
            stats: Stats::new_preallocated(20, 20),
            stat_points: 0,
            current_hp: 100,
            current_mp: 100,
            berserk_points: 0,
            gold: 0,
            beginner_mark: false,
            gm: false,
            state: SpawningState::Finished,
            masteries: vec![],
            skills: vec![],
        },
        return_teleport_id: None,
        reverse: default(),
    }
}

pub(crate) fn join(app: &mut App, id: u32, name: &str) -> (Entity, DetachedPeer) {
    let (connection, peer) = Connection::detached();
    let entity = app.world_mut().spawn((Client(connection), player(id, name))).id();
    (entity, peer)
}

pub(crate) fn received<T: 'static>(peer: &DetachedPeer) -> Vec<T> {
    std::iter::from_fn(|| peer.sent())
        .filter_map(|packet| packet.into_packet::<T>().ok())
        .collect()
}
