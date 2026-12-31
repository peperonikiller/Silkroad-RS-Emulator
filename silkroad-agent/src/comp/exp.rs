use crate::comp::EntityReference;
use crate::sync::Reset;
use bevy::prelude::*;
use derive_more::Constructor;
use std::cmp::max;

const EXP_PER_SP: u64 = 400;

pub(crate) struct ExperienceGained {
    /// Negative after a death.
    pub(crate) exp: i64,
    pub(crate) sp_exp: u64,
    /// The last level crossed by this gain, before later gains or a death.
    pub(crate) new_level: Option<u8>,
    pub(crate) stat_points: Option<u16>,
    pub(crate) from: Option<EntityReference>,
}

#[derive(Component, Default)]
pub(crate) struct Experienced {
    experience: u64,
    sp_exp: u64,
    experience_received: Vec<ExperienceGained>,
}

impl Reset for Experienced {
    fn reset(&mut self) {
        self.experience_received = Vec::new();
    }
}

impl Experienced {
    pub fn new(experience: u64, sp_exp: u64) -> Self {
        Self {
            experience,
            sp_exp,
            experience_received: Vec::new(),
        }
    }

    pub(crate) fn receive(&mut self, exp: u64, sp_exp: u64, from: Option<EntityReference>) {
        self.experience += exp;
        self.sp_exp += sp_exp;
        self.experience_received.push(ExperienceGained {
            exp: exp as i64,
            sp_exp,
            from,
            new_level: None,
            stat_points: None,
        });
    }

    /// Record one signed loss after any previous bar has been included.
    pub(crate) fn lose(&mut self, exp: u64, from: Option<EntityReference>) {
        let exp = exp.min(self.experience);
        self.experience -= exp;
        self.experience_received.push(ExperienceGained {
            exp: -(exp as i64),
            sp_exp: 0,
            from,
            new_level: None,
            stat_points: None,
        });
    }

    /// Gives lost points back without a message. The character data that the
    /// client loads next has them already.
    pub(crate) fn restore(&mut self, exp: u64) {
        self.experience += exp;
    }

    pub(crate) fn experience(&self) -> u64 {
        self.experience
    }

    pub(crate) fn sp_experience(&self) -> u64 {
        self.sp_exp
    }

    pub(crate) fn consume_bar(&mut self, required: u64) -> bool {
        if self.experience < required {
            return false;
        }
        self.experience -= required;
        true
    }

    pub(crate) fn try_level_up(&mut self, required: u64, level: &mut Leveled) -> bool {
        if !self.consume_bar(required) {
            return false;
        }
        level.level_up();
        if let Some(last) = self.experience_received.last_mut() {
            last.new_level = Some(level.current_level());
        }
        true
    }

    /// Only first-time levels award points. Earlier gains that recovered lost
    /// levels keep the balance before this award. A multi-level gain waits for
    /// its last level before recording the balance for its single 0x3056.
    pub(crate) fn record_level_points(&mut self, level: u8, before: u16, after: u16) {
        for gain in &mut self.experience_received {
            let Some(reached) = gain.new_level else { continue };
            if gain.stat_points.is_some() {
                continue;
            }
            if reached < level {
                gain.stat_points = Some(before);
                continue;
            }
            if reached == level {
                gain.stat_points = Some(after);
            }
            break;
        }
    }

    pub(crate) fn convert_sp(&mut self) -> u32 {
        let result = (self.sp_exp / EXP_PER_SP) as u32;
        self.sp_exp %= EXP_PER_SP;
        result
    }

    pub(crate) fn experience_gains(&self) -> &[ExperienceGained] {
        &self.experience_received
    }
}

#[derive(Component, Constructor, Default)]
pub(crate) struct SP {
    sp: u32,
}

impl SP {
    pub(crate) fn gain(&mut self, amount: u32) {
        self.sp += amount;
    }

    pub(crate) fn spend(&mut self, amount: u32) {
        self.sp -= amount;
    }

    pub(crate) fn current(&self) -> u32 {
        self.sp
    }
}

#[derive(Component, Default)]
pub(crate) struct Leveled {
    level: u8,
    max_level: u8,
    leveled_up: i16,
}

impl Reset for Leveled {
    fn reset(&mut self) {
        self.leveled_up = 0;
    }
}

impl Leveled {
    pub(crate) fn current_level(&self) -> u8 {
        self.level
    }

    /// Use the same level for death rewards in Update and PostUpdate. The signed
    /// level change includes XP granted this tick and is reset in Last.
    pub(crate) fn level_before_rewards(&self) -> u8 {
        (i16::from(self.level) - self.leveled_up) as u8
    }

    pub(crate) fn max_level_reached(&self) -> u8 {
        self.max_level
    }

    pub(crate) fn level_up(&mut self) {
        self.level = self.level.saturating_add(1);
        self.max_level = max(self.level, self.max_level);
        self.leveled_up += 1;
    }

    pub(crate) fn delevel(&mut self) {
        self.level = self.level.saturating_sub(1);
        self.leveled_up -= 1;
    }

    pub(crate) fn did_level(&self) -> bool {
        self.leveled_up > 0
    }

    pub fn new(level: u8, max_level: u8) -> Self {
        Self {
            level,
            leveled_up: 0,
            max_level,
        }
    }
}
