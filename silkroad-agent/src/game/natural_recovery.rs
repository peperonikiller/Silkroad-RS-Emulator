//! HP and MP come back without potions, faster while sitting.
//!
//! The client promises it (SRO_MSGTIP_35 "While sitting, your HP and MP
//! increase faster.", UIIT_STT_INPUT_TTDESC_24) and shows it from an ordinary
//! 3057. It holds no amounts and no times, so [`rules`] is a local choice.

use super::recovery::Recovery;
use crate::agent::state::{Dead, Sitting};
use crate::comp::{player::Player, status::ActiveStatusEffects, Health, Mana};
use crate::event::DamageReceiveEvent;
use crate::world::WorldData;
use bevy::prelude::*;
use silkroad_data::skilldata::SkillParam;
use silkroad_game_base::{BadStatusType, SpawningState};
use std::time::Duration;

/// Local balancing. None of these numbers is in the client.
mod rules {
    use std::time::Duration;
    /// Time between two steps.
    pub const INTERVAL: Duration = Duration::from_secs(5);
    /// Percent of the maximum for each step.
    pub const STANDING: u32 = 1;
    pub const SITTING: u32 = 4;
    /// No recovery for this long after dealing or taking a blow.
    pub const AFTER_COMBAT: Duration = Duration::from_secs(10);
}

/// When the next step is due.
#[derive(Component, Default)]
pub(crate) struct NaturalRecovery {
    next: Option<Duration>,
    fought: Option<Duration>,
}

/// The part of `max` for one step. `bonus` is a percentage of the step.
fn step(max: u32, percent: u32, bonus: u32) -> u32 {
    let hundredths = u64::from(max) * u64::from(percent) * (100 + u64::from(bonus));
    u32::try_from(hundredths.div_ceil(10_000)).unwrap_or(u32::MAX)
}

/// `irgc` holds a percentage for HP and one for MP. The Harmony texts call it
/// a faster recovery (inferred: it raises this recovery and nothing else).
fn faster<'a>(params: impl Iterator<Item = &'a SkillParam>) -> (u32, u32) {
    params.fold((0, 0), |sum: (u32, u32), param| match param {
        SkillParam::Extension { tag, values } if tag == "irgc" => {
            let value = |index: usize| values.get(index).copied().unwrap_or(0);
            (sum.0.saturating_add(value(0)), sum.1.saturating_add(value(1)))
        },
        _ => sum,
    })
}

fn active_bonus(status: &ActiveStatusEffects) -> (u32, u32) {
    if status.buffs.is_empty() {
        return (0, 0);
    }
    let skills = WorldData::skills();
    faster(status.buffs.iter().filter_map(|buff| skills.find_id(buff.skill_id)).flat_map(|skill| &skill.params))
}

pub(crate) fn tick(
    time: Res<Time>,
    mut blows: MessageReader<DamageReceiveEvent>,
    mut players: Query<(
        &Player,
        &mut NaturalRecovery,
        &mut Health,
        &mut Mana,
        &ActiveStatusEffects,
        Has<Sitting>,
        Has<Dead>,
        Has<Recovery>,
    )>,
) {
    let now = time.elapsed();
    for blow in blows.read() {
        for entity in [blow.source.0, blow.target.0] {
            if let Ok((_, mut recovery, ..)) = players.get_mut(entity) {
                recovery.fought = Some(now);
            }
        }
    }
    for (player, mut recovery, mut health, mut mana, status, sitting, dead, loading) in &mut players {
        let resting = !dead
            && !loading
            && !health.is_dead()
            && player.character.state == SpawningState::Finished
            && recovery.fought.is_none_or(|at| now >= at + rules::AFTER_COMBAT);
        if !resting {
            recovery.next = None;
            continue;
        }
        let due = *recovery.next.get_or_insert(now + rules::INTERVAL);
        if now < due {
            continue;
        }
        recovery.next = Some(now + rules::INTERVAL);
        let percent = if sitting { rules::SITTING } else { rules::STANDING };
        // Percentages for HP and MP. Every other source of a faster recovery,
        // such as an option on an avatar, has to be added to this pair.
        let (more_hp, more_mp) = active_bonus(status);
        // Inferred from the texts of these states: Zombie turns healing into
        // harm, Combustion and Panic spoil the recovery of MP.
        let bad = &status.bad_status;
        if health.current_health < health.max_health && !bad.has(BadStatusType::Zombie) {
            let amount = step(health.max_health, percent, more_hp);
            health.regenerate(amount);
        }
        if mana.current_mana < mana.max_mana
            && !bad.has(BadStatusType::Combustion)
            && !bad.has(BadStatusType::Panic)
        {
            let amount = step(mana.max_mana, percent, more_mp);
            mana.regenerate(amount);
        }
    }
}

#[cfg(test)]
#[path = "natural_recovery_tests.rs"]
mod tests;
