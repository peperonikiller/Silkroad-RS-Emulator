use crate::config::SpawnOptions;
use crate::world::monster_data::NestRules;
use bevy::prelude::*;
use rand::RngExt;
use silkroad_data::characterdata::RefCharacterData;
use std::time::Duration;
use tracing::trace;

#[derive(Component)]
pub struct Spawner {
    pub active: bool,
    pub radius: f32,
    pub reference: &'static RefCharacterData,
    pub(crate) nest: Option<NestRules>,
    pub target_amount: usize,
    current_amount: usize,
    spawn_check_timer: Timer,
    /// What falls does not come back.
    once: bool,
}

impl Spawner {
    pub(crate) fn new(settings: &SpawnOptions, spawned: &'static RefCharacterData, nest: Option<NestRules>) -> Self {
        Spawner {
            active: false,
            radius: nest.map_or(settings.radius, |nest| nest.generation_radius.min(nest.radius)),
            target_amount: settings.amount,
            reference: spawned,
            nest,
            current_amount: 0,
            spawn_check_timer: Timer::new(Self::respawn_delay(nest), TimerMode::Once),
            once: false,
        }
    }

    pub(crate) fn once(settings: &SpawnOptions, spawned: &'static RefCharacterData, nest: Option<NestRules>) -> Self {
        Self { once: true, ..Self::new(settings, spawned, nest) }
    }

    pub fn deactivate(&mut self) {
        self.active = false;
        self.current_amount = 0;
    }

    pub fn has_spots_available(&self) -> bool {
        self.current_amount < self.target_amount
    }

    pub fn available_spots(&self) -> usize {
        self.target_amount - self.current_amount
    }

    pub fn should_spawn(&mut self, delta: Duration) -> bool {
        if self.has_spots_available() && self.spawn_check_timer.tick(delta).is_finished() {
            self.spawn_check_timer = Timer::new(Self::respawn_delay(self.nest), TimerMode::Once);
            return true;
        }
        false
    }

    fn respawn_delay(nest: Option<NestRules>) -> Duration {
        let (min, max) = nest.map_or((1, 3), |nest| nest.respawn_seconds);
        Duration::from_secs(rand::rng().random_range(min.max(1)..=max.max(min).max(1)))
    }

    pub fn increase_alive(&mut self) {
        self.increase_alive_by(1);
    }

    pub fn increase_alive_by(&mut self, amount: usize) {
        let current = self.current_amount;
        self.current_amount = self.current_amount.saturating_add(amount);
        let new = self.current_amount;
        if self.active {
            trace!(
                "Spawner changed capacity: {}/{} -> {}/{}",
                current,
                self.target_amount,
                new,
                self.target_amount
            );
        }
    }

    pub fn decrease_alive_by(&mut self, amount: usize) {
        let current = self.current_amount;
        self.current_amount = self.current_amount.saturating_sub(amount);
        let new = self.current_amount;
        if self.active {
            trace!(
                "Spawner changed capacity: {}/{} -> {}/{}",
                current,
                self.target_amount,
                new,
                self.target_amount
            );
        }
    }

    pub fn decrease_alive(&mut self) {
        self.decrease_alive_by(1);
        if self.once {
            self.target_amount = self.target_amount.saturating_sub(1);
        }
    }
}
