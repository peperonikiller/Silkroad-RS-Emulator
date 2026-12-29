//! Headless admission uses the same owner-scoped join as character selection.
//! No credentials, transport packets or requested destinations come from the page.
use super::CharacterSelect;
use crate::{
    comp::{
        inventory::PlayerInventory,
        net::{Client, LastAction},
        player::Player,
        Playing,
    },
    event::ClientDisconnectedEvent,
    game::{
        boosters::Boosters,
        macro_settings::hunt::{supply, OfflineHunt, Run},
        recovery::Recovery,
    },
    input::PlayerInputEvent,
    population::SessionToken,
};
use bevy::prelude::*;
use silkroad_agent_persistence::ServerUser;
use silkroad_game_base::SpawningState;
use silkroad_protocol::{
    character::{CharacterJoinRequest, FinishLoading},
    world::WorldResetReady,
};
use skrillax_server::{Connection, DetachedPeer};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use tokio::sync::oneshot;

type Reply = Result<String, &'static str>;
struct Pending {
    user: ServerUser,
    token: SessionToken,
    id: i32,
    name: String,
    reply: oneshot::Sender<Reply>,
}
static QUEUE: Mutex<Vec<Pending>> = Mutex::new(Vec::new());
const TIMEOUT: &str = "Unable to enter the world. Check the character and try again.";
pub(crate) async fn join(user: ServerUser, token: SessionToken, id: i32, name: String) -> Reply {
    let (reply, rx) = oneshot::channel();
    {
        let mut q = QUEUE.lock().unwrap();
        if q.len() >= 16 {
            return Err("Too many starts. Please wait.");
        }
        q.push(Pending {
            user,
            token,
            id,
            name,
            reply,
        });
    }
    tokio::time::timeout(Duration::from_secs(15), rx)
        .await
        .map_err(|_| TIMEOUT)?
        .map_err(|_| TIMEOUT)?
}
#[derive(Component)]
pub(super) struct Joining {
    id: i32,
    peer: DetachedPeer,
    reply: Option<oneshot::Sender<Reply>>,
    until: Instant,
}
pub(super) fn admit(mut commands: Commands, mut joins: MessageWriter<PlayerInputEvent<CharacterJoinRequest>>) {
    for req in std::mem::take(&mut *QUEUE.lock().unwrap()) {
        if req.reply.is_closed() || req.token.is_replaced() {
            continue;
        }
        let (conn, peer) = Connection::detached();
        let e = commands
            .spawn((
                Client(conn),
                LastAction(Instant::now()),
                Playing(req.user, req.token),
                CharacterSelect::default(),
                Joining {
                    id: req.id,
                    peer,
                    reply: Some(req.reply),
                    until: Instant::now() + Duration::from_secs(15),
                },
            ))
            .id();
        joins.write(PlayerInputEvent::new(
            e,
            CharacterJoinRequest {
                character_name: req.name,
            },
        ));
    }
}
pub(super) fn monitor(
    mut commands: Commands,
    mut pending: Query<(Entity, &mut Joining, Has<OfflineHunt>)>,
    loaded: Query<(&Player, &Run, &PlayerInventory, Option<&Boosters>)>,
    mut exits: MessageWriter<ClientDisconnectedEvent>,
) {
    for (e, mut join, offline) in &mut pending {
        while join.peer.sent().is_some() {}
        if offline {
            commands.entity(e).try_remove::<Joining>();
            continue;
        }
        if Instant::now() >= join.until || join.reply.as_ref().is_some_and(|r| r.is_closed()) {
            exits.write(ClientDisconnectedEvent(e));
            continue;
        }
        let Ok((player, run, bag, boosts)) = loaded.get(e) else {
            continue;
        };
        if player.character.state != SpawningState::Finished || boosts.is_none() {
            continue;
        }
        if let Some(reply) = join.reply.take() {
            let result = if player.character.id as i32 != join.id {
                Err(TIMEOUT)
            } else if boosts
                .and_then(|b| b.offline_hunt_until(crate::game::inventory::current_unix_ms()))
                .is_none()
            {
                Err("Premium PLUS expired.")
            } else if !supply::has_return(bag) {
                Err("Put a town return scroll in your bag first.")
            } else {
                Ok(run.key.clone())
            };
            let failed = result.is_err();
            if reply.send(result).is_err() || failed {
                exits.write(ClientDisconnectedEvent(e));
            }
            join.until = Instant::now() + Duration::from_secs(8);
        }
    }
}
/// A detached player has no client to acknowledge a server-initiated world reset.
pub(super) fn loading(
    players: Query<(Entity, &Player, Option<&Recovery>), Or<(With<Joining>, With<OfflineHunt>)>>,
    mut ready: MessageWriter<PlayerInputEvent<WorldResetReady>>,
    mut finish: MessageWriter<PlayerInputEvent<FinishLoading>>,
) {
    for (e, p, recovery) in &players {
        if p.character.state != SpawningState::Loading {
            continue;
        }
        if recovery.and_then(Recovery::destination).is_some() {
            ready.write(PlayerInputEvent::new(e, WorldResetReady));
        } else {
            finish.write(PlayerInputEvent::new(e, FinishLoading));
        }
    }
}
