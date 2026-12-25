use bevy::prelude::*;
use silkroad_game_base::{BadStatusState, BadStatusType, CombatStatModifiers};

/// Active skill buff or weapon imbue on an entity (Player or Monster).
#[derive(Clone, Debug)]
pub(crate) struct ActiveSkillBuff {
    pub skill_id: u32,
    pub group_id: u32,
    pub token: u32,
    pub buff_interference: u32,
    pub remaining_ms: u32,
    pub mods: CombatStatModifiers,
    pub imbue_min: u32,
    pub imbue_max: u32,
    /// State, chance in percent, level, duration in ms and damage per tick.
    pub imbue_status: Option<(BadStatusType, u8, u8, u32, u32)>,
    pub is_imbue: bool,
    pub is_berserk: bool,
    pub bonus_hp: u32,
    pub bonus_mp: u32,
}

/// Unified BadStatus (25-slot debuffs/DoTs/CC) + Active Skill Buffs/Imbues component
/// attached to both Players and Monsters.
#[derive(Component, Default, Clone, Debug)]
pub(crate) struct ActiveStatusEffects {
    pub equipment: crate::game::alchemy::stones::BlueBonuses,
    pub frenzy_until: Option<std::time::Duration>,
    pub bad_status: BadStatusState,
    pub buffs: Vec<ActiveSkillBuff>,
    pub passives: Vec<ActiveSkillBuff>,
    pub last_sent_bad_status_mask: u32,
    /// Players whose debuffs landed under the free PvP rule. Everything
    /// they caused must end with the fight, also after they logged out.
    pub player_sources: Vec<u32>,
}

impl ActiveStatusEffects {
    pub(crate) fn note_player_source(&mut self, source: u32) {
        if !self.player_sources.contains(&source) {
            self.player_sources.push(source);
        }
    }

    /// Inserts a new buff/imbue, replacing any conflicting existing buff (same skill, same group,
    /// another weapon imbue, or matching nonzero interference class). Returns tokens of removed buffs.
    pub(crate) fn add_or_replace_buff(&mut self, buff: ActiveSkillBuff) -> Vec<u32> {
        let mut removed_tokens = Vec::new();
        self.buffs.retain(|existing| {
            let conflicts = existing.skill_id == buff.skill_id
                || existing.group_id == buff.group_id
                || (buff.is_imbue && existing.is_imbue)
                || (buff.buff_interference != 0
                    && existing.buff_interference != 0
                    && existing.buff_interference == buff.buff_interference);
            if conflicts {
                removed_tokens.push(existing.token);
                false
            } else {
                true
            }
        });
        self.buffs.push(buff);
        removed_tokens
    }

    /// Cancels a buff matching either `skill_id` or `token` (used by `0x7074 CancelBuff`).
    pub(crate) fn cancel_buff(&mut self, ref_id_or_token: u32) -> Option<ActiveSkillBuff> {
        let pos = self
            .buffs
            .iter()
            .position(|b| b.skill_id == ref_id_or_token || b.token == ref_id_or_token)?;
        Some(self.buffs.remove(pos))
    }

    /// Advances active skill buff timers by `elapsed_ms`, returning expired buffs.
    pub(crate) fn tick_buffs(&mut self, elapsed_ms: u32) -> Vec<ActiveSkillBuff> {
        if elapsed_ms == 0 || self.buffs.is_empty() {
            return Vec::new();
        }
        let mut expired = Vec::new();
        let mut idx = 0;
        while idx < self.buffs.len() {
            if self.buffs[idx].remaining_ms <= elapsed_ms {
                expired.push(self.buffs.remove(idx));
            } else {
                self.buffs[idx].remaining_ms -= elapsed_ms;
                idx += 1;
            }
        }
        expired
    }

    /// Clears all debuffs and buffs (e.g., on entity death). Returns `(had_bad_status, removed_buff_tokens)`.
    pub(crate) fn clear_all(&mut self) -> (bool, Vec<u32>) {
        let had_bad = self.bad_status.clear_all();
        self.player_sources.clear();
        let tokens: Vec<u32> = self.buffs.drain(..).map(|b| b.token).collect();
        (had_bad, tokens)
    }

    /// Aggregates all active skill buffs and BadStatus debuff modifiers into a single `CombatStatModifiers`.
    pub(crate) fn aggregate_modifiers(&self) -> CombatStatModifiers {
        let mut mods = CombatStatModifiers::default();
        for buff in self.buffs.iter().chain(&self.passives) {
            mods.phy_atk_pct += buff.mods.phy_atk_pct;
            mods.mag_atk_pct += buff.mods.mag_atk_pct;
            mods.phy_def_pct += buff.mods.phy_def_pct;
            mods.mag_def_pct += buff.mods.mag_def_pct;
            mods.phy_def_flat += buff.mods.phy_def_flat;
            mods.mag_def_flat += buff.mods.mag_def_flat;
            mods.hit_rate_flat += buff.mods.hit_rate_flat;
            mods.parry_rate_flat += buff.mods.parry_rate_flat;
            mods.parry_rate_pct += buff.mods.parry_rate_pct;
            mods.crit_flat += buff.mods.crit_flat;
            mods.block_flat += buff.mods.block_flat;
            mods.speed_pct += buff.mods.speed_pct;
            if buff.mods.snow_shield_absorb_pct > mods.snow_shield_absorb_pct {
                mods.snow_shield_absorb_pct = buff.mods.snow_shield_absorb_pct;
            }
            mods.berserk_bonus += buff.mods.berserk_bonus;
        }
        self.bad_status.apply_modifiers(&mut mods);
        mods
    }

    pub(crate) fn active_imbue(&self) -> Option<&ActiveSkillBuff> {
        self.buffs.iter().find(|b| b.is_imbue)
    }

    pub(crate) fn snow_shield_pct(&self) -> f32 {
        self.buffs
            .iter()
            .map(|b| b.mods.snow_shield_absorb_pct)
            .fold(0.0f32, f32::max)
    }

    pub(crate) fn is_berserk(&self) -> bool {
        self.frenzy_until.is_some() || self.buffs.iter().any(|b| b.is_berserk)
    }

    pub(crate) fn is_action_blocked(&self) -> bool {
        self.bad_status.is_action_blocked()
    }

    pub(crate) fn is_movement_blocked(&self) -> bool {
        self.bad_status.is_movement_blocked()
    }

    pub(crate) fn total_bonus_hp(&self) -> u32 {
        self.buffs.iter().chain(&self.passives).map(|b| b.bonus_hp).sum()
    }

    pub(crate) fn total_bonus_mp(&self) -> u32 {
        self.buffs.iter().chain(&self.passives).map(|b| b.bonus_mp).sum()
    }
}
