//! Individual equipment contributions, before character stats, mastery and buffs.
use super::RefItemData;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct EquipmentBonuses {
    pub physical_attack: [f32; 2],
    pub magical_attack: [f32; 2],
    pub physical_defense: f32,
    pub magical_defense: f32,
    pub physical_absorption: f32,
    pub magical_absorption: f32,
    pub hit: f32,
    pub parry: f32,
    pub critical: f32,
    pub block: f32,
    /// Reinforcement in tenths of a percent, as stored by Media.
    pub physical_reinforce: f32,
    pub magical_reinforce: f32,
    pub physical_attack_reinforce: [f32; 2],
    pub magical_attack_reinforce: [f32; 2],
}

/// Mirrors 0x00552130: unpacks 5-bit equipment stat variance field (0..31).
pub fn unpack_variance_5bit(variance: u64, stat_index: u8) -> u8 {
    ((variance >> (u64::from(stat_index) * 5)) & 0x1F) as u8
}

/// Mirrors 0x00555910 / 0x005591E0: computes base equipment stat from min/max, 5-bit variance (0..31),
/// and total Plus (OptLevel + AdvElixir).
pub fn calc_base_equip_stat(min_val: f32, max_val: f32, opt_inc: f32, var5bit: u8, total_opt: u8) -> f32 {
    let ratio = f32::from(var5bit.min(31)) / 31.0;
    let rolled = min_val + (max_val - min_val) * ratio;
    rolled + opt_inc * f32::from(total_opt)
}

impl RefItemData {
    /// 1.696 ordinary equipment paths 0075EF20, 0075EAB0, 00760820, 00760FB0.
    /// Only attack and rate fields are converted to integers at this stage.
    pub fn bonuses(&self, variance: u64, plus: u8) -> EquipmentBonuses {
        let c = &self.combat;
        let roll = |index, low, high, inc| {
            calc_base_equip_stat(low, high, inc, unpack_variance_5bit(variance, index), plus)
        };
        // Shields put block before both defenses. Armor puts parry after them.
        let shield = self.common.type_id.2 == 4;
        let defense = if shield { 4 } else { 3 };
        let physical = |low, high| roll(4, low, high, c.p_atk_inc).trunc();
        let magical = |low, high| roll(5, low, high, c.m_atk_inc).trunc();

        EquipmentBonuses {
            physical_attack: [
                physical(c.p_atk_min_l, c.p_atk_min_u),
                physical(c.p_atk_max_l, c.p_atk_max_u),
            ],
            magical_attack: [
                magical(c.m_atk_min_l, c.m_atk_min_u),
                magical(c.m_atk_max_l, c.m_atk_max_u),
            ],
            physical_defense: roll(defense, c.pd_l, c.pd_u, c.pd_inc),
            magical_defense: roll(defense + 1, c.md_l, c.md_u, c.md_inc),
            physical_absorption: roll(0, c.par_l, c.par_u, c.par_inc),
            magical_absorption: roll(1, c.mar_l, c.mar_u, c.mar_inc),
            hit: roll(3, c.hr_l, c.hr_u, 0.).trunc() + (c.hr_inc * f32::from(plus)).trunc(),
            parry: roll(5, c.er_l, c.er_u, c.er_inc).trunc(),
            critical: roll(6, c.chr_l, c.chr_u, c.hr_inc).trunc(),
            block: roll(3, c.br_l, c.br_u, 0.).trunc(),
            physical_reinforce: roll(1, c.pd_str_l, c.pd_str_u, 0.),
            magical_reinforce: roll(2, c.md_int_l, c.md_int_u, 0.),
            physical_attack_reinforce: [
                roll(1, c.pa_str_min_l, c.pa_str_min_u, 0.),
                roll(1, c.pa_str_max_l, c.pa_str_max_u, 0.),
            ],
            magical_attack_reinforce: [
                roll(2, c.ma_int_min_l, c.ma_int_min_u, 0.),
                roll(2, c.ma_int_max_l, c.ma_int_max_u, 0.),
            ],
        }
    }
}
