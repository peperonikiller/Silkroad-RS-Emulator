//! Flat doses are valued once, using the same attributes as the character
//! window. Only pending installments live here, for the lifetime of the player.
use super::recovery::Recovery;
use crate::agent::state::{AgentState, AgentStateQueue, Dead, Transition};
use crate::comp::{player::Player, status::ActiveStatusEffects, EntityReference, GameEntity, Health, Mana};
use crate::event::EntityDeath;
use bevy::prelude::*;
use silkroad_game_base::{BadStatusType, SpawningState, Stats};
use std::time::Duration;

const PARTS: u64 = 5;

fn scaled(base: isize, level: u8, attribute: u16) -> u32 {
    let growth = 1.02_f64.powi(i32::from(level.saturating_sub(1)));
    (base.max(0) as f64 * (416.0 + f64::from(attribute)) / 416.0 * growth) as u32
}

struct Dose {
    start: Duration,
    total: u32,
    paid: u32,
}

impl Dose {
    // Round the cumulative amount so a delayed frame can catch up exactly
    // once and the last installment always pays the remaining points.
    fn advance(&mut self, now: Duration) -> u32 {
        let parts = 1 + now.saturating_sub(self.start).as_secs().min(PARTS - 1);
        let due = (u64::from(self.total) * parts / PARTS) as u32;
        let gain = due.saturating_sub(self.paid);
        self.paid += gain;
        gain
    }
}

#[derive(Default)]
struct Bar(Vec<Dose>);

impl Bar {
    fn start(&mut self, now: Duration, flat: u32, percent: isize, max: u32, current: u32) -> u32 {
        let instant = (u64::from(max) * percent.clamp(0, 100) as u64 / 100) as u32;
        let pending = self
            .0
            .iter()
            .fold(instant, |sum, dose| sum.saturating_add(dose.total - dose.paid));
        if flat == 0 || current.saturating_add(pending) >= max {
            return instant;
        }
        let mut dose = Dose {
            start: now,
            total: flat,
            paid: 0,
        };
        let first = dose.advance(now);
        self.0.push(dose);
        instant.saturating_add(first)
    }

    fn advance(&mut self, now: Duration) -> u32 {
        let mut gain = 0u32;
        self.0.retain_mut(|dose| {
            gain = gain.saturating_add(dose.advance(now));
            dose.paid < dose.total
        });
        gain
    }
}

#[derive(Component, Default)]
pub(crate) struct PotionRecovery {
    hp: Bar,
    mp: Bar,
}

impl PotionRecovery {
    pub(super) fn drink(
        &mut self,
        now: Duration,
        params: [isize; 4],
        level: u8,
        stats: Stats,
        status: &ActiveStatusEffects,
        health: &mut Health,
        mana: &mut Mana,
    ) -> bool {
        let [hp, hp_pct, mp, mp_pct] = params;
        let hp = self.hp.start(
            now,
            scaled(hp, level, stats.strength()),
            hp_pct,
            health.max_health,
            if status.bad_status.has(BadStatusType::Zombie) {
                0
            } else {
                health.current_health
            },
        );
        let mp = self.mp.start(
            now,
            scaled(mp, level, stats.intelligence()),
            mp_pct,
            mana.max_mana,
            mana.current_mana,
        );
        self.apply(hp, mp, status, health, mana)
    }

    fn apply(&mut self, hp: u32, mp: u32, status: &ActiveStatusEffects, health: &mut Health, mana: &mut Mana) -> bool {
        // Inversion follows the current status, including a cure between ticks.
        let delta = status.bad_status.resolve_hp_potion_delta(hp);
        if delta < 0 {
            health.reduce(delta.unsigned_abs());
        } else if hp > 0 && health.current_health < health.max_health {
            health.regenerate(hp);
        }
        if mp > 0 && mana.current_mana < mana.max_mana {
            mana.regenerate(mp);
        }
        self.discard_full_bars(status, health, mana);
        delta < 0
    }

    fn discard_full_bars(&mut self, status: &ActiveStatusEffects, health: &Health, mana: &Mana) {
        if health.is_dead()
            || (health.current_health >= health.max_health && !status.bad_status.has(BadStatusType::Zombie))
        {
            self.hp.0.clear();
        }
        if health.is_dead() || mana.current_mana >= mana.max_mana {
            self.mp.0.clear();
        }
    }
}

pub(super) fn fatal_hit(cmd: &mut Commands, queue: &mut AgentStateQueue, entity: Entity, object: GameEntity) {
    cmd.write_message(EntityDeath {
        died: EntityReference(entity, object),
        killer: None,
    });
    queue.clear();
    queue.push(Transition::force(AgentState::Dead));
}

pub(super) fn tick(
    time: Res<Time>,
    mut cmd: Commands,
    mut players: Query<(
        Entity,
        &GameEntity,
        &Player,
        &mut PotionRecovery,
        &mut Health,
        &mut Mana,
        &ActiveStatusEffects,
        &mut AgentStateQueue,
        Has<Dead>,
        Has<Recovery>,
    )>,
) {
    let now = time.elapsed();
    for (entity, object, player, mut doses, mut health, mut mana, status, mut queue, dead, loading) in &mut players {
        if doses.hp.0.is_empty() && doses.mp.0.is_empty() {
            continue;
        }
        if dead || loading || health.is_dead() || player.character.state != SpawningState::Finished {
            doses.hp.0.clear();
            doses.mp.0.clear();
            continue;
        }
        let hp = doses.hp.advance(now);
        let mp = doses.mp.advance(now);
        if hp == 0 && mp == 0 {
            // Equipment changes and other healing can fill a bar between installments.
            doses.discard_full_bars(status, &health, &mana);
            continue;
        }
        doses.apply(hp, mp, status, &mut health, &mut mana);
        if health.is_dead() {
            fatal_hit(&mut cmd, &mut queue, entity, *object);
        }
    }
}

#[cfg(test)]
#[path = "potion_tests.rs"]
mod tests;
