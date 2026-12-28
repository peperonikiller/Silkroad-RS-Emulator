//! What a death costs: a part of the experience. See docs/systems/death.md.
use super::arena::Contestant;
use super::contest::{ContestKind, Contests};
use super::free_pvp::FreePvp;
use super::jobs::Dress;
use crate::comp::exp::{Experienced, Leveled};
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::config::GameConfig;
use crate::event::EntityDeath;
use crate::world::WorldData;
use bevy::prelude::*;

/// SRO_MSGTIP_54, "Experience will be decreased when you die from level 5 onwards."
const FROM_LEVEL: u8 = 5;

/// What the last death took. A resurrection skill gives a part of it back.
#[derive(Component)]
pub(crate) struct LostExperience(u64);

impl LostExperience {
    pub(super) fn part(&self, percent: u8) -> u64 {
        self.0 * u64::from(percent.min(100)) / 100
    }
}

/// Counted from what the whole level needs. The level itself is never lost.
fn price(level: u8, experience: u64, required: u64, percent: u8) -> u64 {
    if level < FROM_LEVEL { 0 } else { (required * u64::from(percent.min(100)) / 100).min(experience) }
}

pub(crate) fn lose_experience(
    mut deaths: MessageReader<EntityDeath>,
    mut players: Query<
        (&Leveled, &mut Experienced, Option<&FreePvp>, Option<&Contests>, Dress, Has<Contestant>, Option<&Position>),
        With<Player>,
    >,
    everyone: Query<Has<Player>>,
    settings: Res<GameConfig>,
    instances: Option<Res<super::instance::Instances>>,
    mut commands: Commands,
) {
    for death in deaths.read() {
        // There is no murderer status on this server, so a player never costs experience.
        let killer = death.killer.and_then(|killer| everyone.get(killer.0).ok());
        if killer == Some(true) {
            continue;
        }
        let Ok((level, mut experience, pvp, contests, dress, contestant, place)) = players.get_mut(death.died.0) else {
            continue;
        };
        let organised = [ContestKind::Fortress, ContestKind::Arena, ContestKind::Flag];
        let fights = |kind| contests.is_some_and(|contests| contests.takes_part_in(kind));
        // Poison without a known source can come from an opponent, also one who left.
        let opponents = pvp.is_some_and(|pvp| pvp.team() != 0)
            || dress.side().is_some()
            || fights(ContestKind::GuildWar);
        let duel = instances.as_ref().zip(place).is_some_and(|(instances, place)| instances.spares(place));
        let spared = contestant || duel || organised.into_iter().any(fights) || killer.is_none() && opponents;
        let required = WorldData::levels().get_exp_for_level(level.current_level()).unwrap_or(0);
        let lost = match spared {
            true => 0,
            false => price(level.current_level(), experience.experience(), required, settings.death_experience_loss),
        };
        if lost > 0 {
            experience.lose(lost, death.killer);
        }
        commands.entity(death.died.0).try_insert(LostExperience(lost));
    }
}

#[cfg(test)]
#[path = "death_tests.rs"]
mod tests;
