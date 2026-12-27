//! The window with the points: 74DF and 74E0.
use super::season::Season;
use super::AGENTS;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::GameEntity;
use crate::config::GameConfig;
use crate::game::jobs::job_type;
use crate::game::target::MAX_TARGET_DISTANCE;
use crate::input::PlayerInputEvent;
use crate::world::EntityLookup;
use bevy::prelude::*;
use silkroad_game_base::SpawningState;
use silkroad_protocol::egypt_temple::{TemplePointsRefresh, TemplePointsReply, TemplePointsRequest, TemplePointsUpdate};
use silkroad_protocol::world::JobType;

/// "Only members are able to use this."
const MEMBERS_ONLY: TemplePointsReply = TemplePointsReply::Failure { reason: 1 };

pub(super) fn answer(
    mut requests: MessageReader<PlayerInputEvent<TemplePointsRequest>>,
    mut refreshes: MessageReader<PlayerInputEvent<TemplePointsRefresh>>,
    players: Query<(&Client, &Player, &Position)>,
    agents: Query<(&GameEntity, &Position)>,
    lookup: Res<EntityLookup>,
    season: Res<Season>,
    settings: Res<GameConfig>,
) {
    let member = |entity| {
        let (client, player, position) = players.get(entity).ok()?;
        let ready = player.character.state == SpawningState::Finished;
        ready.then_some((client, job_type(player.user.job), position))
    };
    for request in requests.read() {
        let Some((client, job, position)) = member(request.player) else { continue };
        let admitted = job != JobType::None && match request.input {
            TemplePointsRequest::Icon => true,
            TemplePointsRequest::Npc { unique_id } => {
                let agent = lookup.get_entity_for_id(unique_id).and_then(|agent| agents.get(agent).ok());
                agent.filter(|(_, place)| position.gap_to(place) < MAX_TARGET_DISTANCE).is_some_and(|(object, _)| {
                    AGENTS.iter().any(|&(id, side)| id == object.ref_id && side.is_none_or(|side| side == job))
                })
            },
        };
        client.send(if admitted {
            let [anubis, haroeris] = [0, 1].map(|group| season.standing(group, &settings.egypt_temple));
            TemplePointsReply::Standings { anubis, haroeris }
        } else {
            MEMBERS_ONLY
        });
    }
    for request in refreshes.read() {
        if let Some((client, ..)) = member(request.player).filter(|(_, job, _)| *job != JobType::None) {
            client.send(TemplePointsUpdate { anubis: season.points(0), haroeris: season.points(1) });
        }
    }
}
