//! Victories over the other union for "Executing 20 Thieves at Level 105 and Higher".
use super::{in_temple, LEVEL};
use crate::comp::exp::Leveled;
use crate::comp::inventory::PlayerInventory;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::{GameEntity, Health};
use crate::event::EntityDeath;
use crate::game::contest::{ContestKind, Contests};
use crate::game::jobs::side_of;
use bevy::prelude::*;
use std::collections::HashMap;
use std::time::Duration;

/// Local rule against killing a friend again and again: every account counts once an hour
/// for the same character.
const AGAIN: Duration = Duration::from_secs(60 * 60);

/// This player defeated somebody of the other union in the temple.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TempleKill(pub(crate) Entity);

/// The winner's character and the loser's account, with the time.
#[derive(Resource, Default)]
pub(super) struct Repeats(HashMap<(u32, i32), Duration>);

pub(super) fn credit(
    mut deaths: MessageReader<EntityDeath>,
    players: Query<(&GameEntity, &Player, &Position, &Contests, &PlayerInventory, &Leveled, &Health)>,
    mut repeats: ResMut<Repeats>,
    time: Res<Time<Real>>,
    mut kills: MessageWriter<TempleKill>,
) {
    for death in deaths.read() {
        let Some(source) = death.killer else { continue };
        let (Ok((a, winner, from, side_a, bag_a, ..)), Ok((b, loser, to, side_b, bag_b, level, health))) =
            (players.get(source.0), players.get(death.died.0))
        else {
            continue;
        };
        let here = |position: &Position| position.copy_number() == 0 && in_temple(position.position().region());
        if a.unique_id != source.1.unique_id
            || b.unique_id != death.died.1.unique_id
            || !health.is_dead()
            || winner.user.id == loser.user.id
            || !here(from)
            || !here(to)
            || !side_a.opposes_in(ContestKind::Job, side_b)
            || side_of(bag_a) == side_of(bag_b)
            || level.current_level() < LEVEL
        {
            continue;
        }
        let now = time.elapsed();
        repeats.0.retain(|_, last| now - *last < AGAIN);
        let pair = (winner.character.id, loser.user.id);
        if let std::collections::hash_map::Entry::Vacant(entry) = repeats.0.entry(pair) {
            entry.insert(now);
            kills.write(TempleKill(source.0));
        }
    }
}
