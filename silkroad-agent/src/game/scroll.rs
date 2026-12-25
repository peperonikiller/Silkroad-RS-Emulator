use crate::comp::{net::Client, player::PendingReturnScroll, GameEntity};
use crate::input::PlayerInputEvent;
use crate::sync::{SynchronizationCollector, Update};
use bevy::prelude::*;
use silkroad_protocol::world::{CancelReturn, CancelReturnResult, EntityUpdateState, UpdatedState};

#[cfg(test)]
mod tests;

/// The client sends no item or destination. Cancellation applies only to the
/// sender's live cast. A consumed scroll is never recreated on interruption.
pub(super) fn cancel_return(
    mut requests: MessageReader<PlayerInputEvent<CancelReturn>>,
    mut cmd: Commands,
    players: Query<(&Client, &GameEntity, Has<PendingReturnScroll>)>,
    collector: Res<SynchronizationCollector>,
) {
    // Component removal is deferred until this system finishes.
    let mut cancelled = std::collections::HashSet::new();
    for event in requests.read() {
        let Ok((client, identity, casting)) = players.get(event.player) else {
            continue;
        };
        if !casting || !cancelled.insert(event.player) {
            client.send(CancelReturnResult::Failure(0));
            continue;
        }
        cmd.entity(event.player).try_remove::<PendingReturnScroll>();
        client.send(CancelReturnResult::Success);
        collector.send_update(Update::update_all(
            event.player,
            EntityUpdateState {
                unique_id: identity.unique_id,
                update: UpdatedState::Scroll(0),
            },
        ));
    }
}
