use super::{commands::Owner, raid, store, Companions, Kind};
use crate::comp::pos::Position;
use crate::event::ClientDisconnectedEvent;
use crate::ext::DbPool;
use crate::game::drop::SpawnDrop;
use crate::persistence::{retry_rolled_back, ProgressionWrites};
use crate::tasks::TaskCreator;
use bevy::prelude::*;
use silkroad_game_base::Item;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

struct Departure {
    carrier: u32,
    trader: String,
    place: Position,
    cargo: Receiver<Result<Vec<Item>, sqlx::Error>>,
}

#[derive(Resource, Default)]
pub(super) struct Departures(Vec<Departure>);

/// Last runs after the final bag and summon saves, before session despawn.
/// A logout countdown (which can be cancelled) is not a departure.
pub(super) fn dismiss(
    mut events: MessageReader<ClientDisconnectedEvent>,
    mut companions: ResMut<Companions>,
    mut owners: Query<Owner>,
    mut pending: ResMut<Departures>,
    mut writes: ResMut<ProgressionWrites>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
) {
    for &ClientDisconnectedEvent(entity) in events.read() {
        let Some(cart) = companions.0.get_mut(&(entity, Kind::Transport)) else { continue };
        if cart.ending {
            continue;
        }
        let Ok(owner) = owners.get_mut(entity) else { continue };
        cart.ending = true;
        // In a protected town the carrier cannot be attacked. The normal
        // ordered trade and pet saves already own the authoritative bag.
        // Never overwrite a pending sale from the in-memory snapshot.
        if cart.position.copy_number() == 0 && owner.position.copy_number() == 0
            && crate::world::monster_data::is_town(cart.position.location().region())
            && crate::world::monster_data::is_town(owner.position.location().region())
        {
            continue;
        }
        let character = owner.player.character.id;
        let pet = cart.pet;
        let pool = (**pool).clone();
        let cargo = writes.enqueue(&tasks, owner.player.user.id, async move {
            retry_rolled_back(|| store::unload(&pool, character, pet)).await
        });
        pending.0.push(Departure { carrier: character, trader: owner.shown_name().to_owned(), place: cart.position, cargo });
    }
}

pub(super) fn publish(mut pending: ResMut<Departures>, mut drops: MessageWriter<SpawnDrop>) {
    pending.0.retain_mut(|departure| {
        match departure.cargo.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Err(TryRecvError::Closed) => tracing::error!("Logout cargo write cancelled"),
            Ok(Err(error)) => tracing::error!(%error, "Could not confirm logout cargo loss"),
            Ok(Ok(items)) => {
                for item in items {
                    drops.write(raid::cargo_drop(item, &departure.place, &departure.trader, departure.carrier));
                }
            }
        }
        false
    });
}
