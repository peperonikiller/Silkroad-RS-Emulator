//! Temporary combat protection after changing maps or coming back to life.
use super::{fortress, recovery::Recovery, stealth};
use crate::agent::state::Dead;
use crate::comp::{
    GameEntity, Health, damage::Invincible, player::Player, pos::Position, status::ActiveStatusEffects,
    visibility::Invisible,
};
use crate::sync::{SynchronizationCollector, Update};
use bevy::prelude::*;
use silkroad_game_base::SpawningState;
use silkroad_protocol::world::{BodyState, EntityUpdateState};
use std::time::Duration;

#[derive(Component)]
pub(crate) struct Untouchable {
    until: Duration,
}

fn duration(fort: bool) -> Duration {
    Duration::from_secs(if fort { 10 } else { 5 })
}

// Recovery ends only after the client acknowledges the reset. A resurrection
// without a load removes Dead directly. Never count loading time or a new login.
pub(super) fn protect(
    mut arrivals: RemovedComponents<Recovery>,
    mut revivals: RemovedComponents<Dead>,
    players: Query<
        (&Player, &GameEntity, &Health, &Position, &ActiveStatusEffects, Has<Invisible>, Has<Invincible>),
        (Without<Dead>, Without<Recovery>),
    >,
    time: Res<Time<Real>>,
    collector: Res<SynchronizationCollector>,
    mut commands: Commands,
) {
    let mut seen = std::collections::HashSet::new();
    for entity in arrivals.read().chain(revivals.read()) {
        let Ok((player, id, hp, pos, status, invisible, invincible)) = players.get(entity) else { continue };
        if hp.is_dead() || player.character.state != SpawningState::Finished || !seen.insert(entity) {
            continue;
        }
        let fort = fortress::catalog::at(pos.location().region()).is_some();
        let until = time.elapsed() + duration(fort);
        commands.entity(entity).insert(Untouchable { until });
        // The body byte is shared with Berserk and hiding. Preserve those looks.
        if !invisible && !invincible && stealth::body_state(status) == BodyState::None {
            collector.send_update(Update::update_all(entity, EntityUpdateState::body(id.unique_id, BodyState::Untouchable)));
        }
    }
}

pub(super) fn expire(
    players: Query<(
        Entity, &Untouchable, &GameEntity, &ActiveStatusEffects,
        Has<Recovery>, Has<Dead>, Has<Invisible>, Has<Invincible>,
    )>,
    time: Res<Time<Real>>,
    collector: Res<SynchronizationCollector>,
    mut commands: Commands,
) {
    for (entity, protection, id, status, travelling, dead, invisible, invincible) in &players {
        if !travelling && !dead && time.elapsed() < protection.until {
            continue;
        }
        commands.entity(entity).remove::<Untouchable>();
        if !travelling && !dead && !invisible && !invincible && stealth::body_state(status) == BodyState::None {
            collector.send_update(Update::update_all(entity, EntityUpdateState::body(id.unique_id, BodyState::None)));
        }
    }
}
