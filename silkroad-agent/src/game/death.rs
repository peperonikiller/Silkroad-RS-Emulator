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

/// What the last death took, including the size of any bar we fell back into.
#[derive(Component, Default)]
pub(crate) struct LostExperience {
    amount: u64,
    lower_bar: Option<u64>,
}

fn percent_of(value: u64, percent: u8) -> u64 {
    (u128::from(value) * u128::from(percent.min(100)) / 100) as u64
}

impl LostExperience {
    #[cfg(test)]
    pub(super) fn for_test(amount: u64) -> Self {
        Self { amount, lower_bar: None }
    }

    fn charge(
        level: &mut Leveled,
        xp: &mut Experienced,
        percent: u8,
        killer: Option<crate::comp::EntityReference>,
        required: impl Fn(u8) -> Option<u64>,
    ) -> Self {
        let current = level.current_level();
        if current < FROM_LEVEL || percent == 0 {
            return Self::default();
        }
        let cost = percent_of(required(current).unwrap_or(0), percent);
        // The client accepts one level down in a negative 0x3056, only above level 5.
        let lower_bar = if cost > xp.experience() && current > FROM_LEVEL {
            required(current - 1).filter(|&bar| bar > 0)
        } else {
            None
        };
        if let Some(bar) = lower_bar {
            level.delevel();
            xp.restore(bar);
        }
        let amount = cost.min(xp.experience());
        if amount > 0 {
            xp.lose(amount, killer);
        }
        Self { amount, lower_bar }
    }

    /// Regaining a level grants no new stats. A reset sends the final level and EXP together.
    /// `on_the_spot` there is none, so the client gets the gain as 0x3056.
    pub(super) fn refund(&self, percent: u8, level: &mut Leveled, xp: &mut Experienced, on_the_spot: bool) {
        let back = percent_of(self.amount, percent);
        if on_the_spot {
            if back > 0 {
                xp.receive(back, 0, None);
            }
            if let Some(bar) = self.lower_bar {
                xp.try_level_up(bar, level);
            }
            return;
        }
        xp.restore(back);
        if let Some(bar) = self.lower_bar {
            if xp.consume_bar(bar) {
                level.level_up();
            }
        }
    }
}

pub(crate) fn lose_experience(
    mut deaths: MessageReader<EntityDeath>,
    mut players: Query<
        (&mut Leveled, &mut Experienced, Option<&FreePvp>, Option<&Contests>, Dress, Has<Contestant>, Option<&Position>),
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
        let Ok((mut level, mut experience, pvp, contests, dress, contestant, place)) = players.get_mut(death.died.0) else {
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
        let lost = if spared {
            LostExperience::default()
        } else {
            LostExperience::charge(&mut level, &mut experience, settings.death_experience_loss, death.killer, |l| {
                WorldData::levels().get_exp_for_level(l)
            })
        };
        commands.entity(death.died.0).try_insert(lost);
    }
}

#[cfg(test)]
#[path = "death_tests.rs"]
mod tests;
