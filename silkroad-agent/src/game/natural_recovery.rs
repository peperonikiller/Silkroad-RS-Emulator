//! Players recover HP and MP on a four-second clock. See
//! docs/systems/natural-recovery.md for the observations and estimates.
use super::alchemy::stones::BlueBonuses;
use super::recovery::Recovery;
use crate::agent::state::{Dead, Moving, Sitting};
use crate::comp::{player::Player, status::ActiveStatusEffects, Health, Mana};
use crate::world::WorldData;
use bevy::prelude::*;
use silkroad_data::skilldata::SkillParam;
use silkroad_game_base::{BadStatusType, SpawningState};
use std::time::Duration;

const INTERVAL: Duration = Duration::from_secs(4);
// Observed standing HP increments fit 0.5% rounded to nearest.
// The shared MP rate and fourfold sitting multiplier are estimates.
const STANDING_BASIS_POINTS: u32 = 50;
const SITTING_BASIS_POINTS: u32 = 4 * STANDING_BASIS_POINTS;

#[derive(Component, Default)]
pub(crate) struct NaturalRecovery {
    next: Option<Duration>,
}

/// Apply the percentage of buffs and gear before rounding, with at least one point per tick.
fn step(max: u32, basis_points: u32, bonus: u32) -> u32 {
    let scaled = u128::from(max) * u128::from(basis_points) * (100 + u128::from(bonus));
    ((scaled + 500_000) / 1_000_000).clamp(1, u128::from(max.max(1))) as u32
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

/// Buffs and worn gear raise the same recovery, so their percentages add up.
fn total(buffs: (u32, u32), gear: &BlueBonuses) -> (u32, u32) {
    (
        buffs.0.saturating_add(gear.hp_recovery_pct.into()),
        buffs.1.saturating_add(gear.mp_recovery_pct.into()),
    )
}

pub(crate) fn tick(
    time: Res<Time>,
    mut players: Query<(
        &Player,
        &mut NaturalRecovery,
        &mut Health,
        &mut Mana,
        &ActiveStatusEffects,
        Has<Sitting>,
        Has<Moving>,
        Has<Dead>,
        Has<Recovery>,
    )>,
) {
    let now = time.elapsed();
    for (player, mut recovery, mut health, mut mana, status, sitting, moving, dead, loading) in &mut players {
        if dead || loading || health.is_dead() || player.character.state != SpawningState::Finished {
            recovery.next = None;
            continue;
        }
        let due = *recovery.next.get_or_insert(now + INTERVAL);
        if now < due {
            continue;
        }
        // Preserve the cadence across short frame delays, never bank missed ticks.
        recovery.next = Some(if now >= due + INTERVAL { now + INTERVAL } else { due + INTERVAL });
        if moving || (health.current_health >= health.max_health && mana.current_mana >= mana.max_mana) {
            continue;
        }
        let rate = if sitting { SITTING_BASIS_POINTS } else { STANDING_BASIS_POINTS };
        let (more_hp, more_mp) = total(active_bonus(status), &status.equipment);
        // Inferred from the texts of these states: Zombie turns healing into
        // harm, Combustion and Panic spoil the recovery of MP.
        let bad = &status.bad_status;
        if health.current_health < health.max_health && !bad.has(BadStatusType::Zombie) {
            let amount = step(health.max_health, rate, more_hp);
            health.regenerate(amount);
        }
        if mana.current_mana < mana.max_mana
            && !bad.has(BadStatusType::Combustion)
            && !bad.has(BadStatusType::Panic)
        {
            let amount = step(mana.max_mana, rate, more_mp);
            mana.regenerate(amount);
        }
    }
}

#[cfg(test)]
#[path = "natural_recovery_tests.rs"]
mod tests;
