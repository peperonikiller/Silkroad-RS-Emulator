//! Authoritative Silkroad Online combat, character stat, and progression formulas
//! recovered from SR_GameServer.exe reverse engineering (Phases 1D, 1F.1, 1W-A, 1W-E).

use silkroad_data::itemdata::RefItemData;

/// Combat hit flags (Phase 1F.1 0x00495670 / 0x00495B30)
pub const HIT_FLAG_NONE: u8 = 0x00;
pub const HIT_FLAG_CRITICAL: u8 = 0x02; // Physical-only 2.0x doubling (no effect in Magical)
pub const HIT_FLAG_BERSERK: u8 = 0x04; // h = P(A,189) + 2.0 in both Physical & Magical
pub const HIT_FLAG_SKILL_FLAT_ADD: u8 = 0x08; // Physical-only flat add before defense
pub const HIT_FLAG_BYPASS_DEF_ABS: u8 = 0x20; // Skips both absorption and defense

/// SnowShield MP cost ratio (0x00DC9D60 = 1.5f)
pub const SNOW_SHIELD_MP_RATIO: f32 = 1.5;

/// Aggregate modifiers contributed by active buffs and debuffs.
#[derive(Copy, Clone, Debug, Default)]
pub struct CombatStatModifiers {
    pub phy_atk_pct: f32,
    pub mag_atk_pct: f32,
    pub phy_def_pct: f32,
    pub mag_def_pct: f32,
    pub phy_def_flat: f32,
    pub mag_def_flat: f32,
    pub hit_rate_flat: f32,
    pub parry_rate_flat: f32,
    pub parry_rate_pct: f32,
    pub crit_flat: f32,
    pub block_flat: f32,
    pub speed_pct: f32,
    pub snow_shield_absorb_pct: f32,
    pub berserk_bonus: f32,
}

/// Complete character combat stats used for both 0x303D (C-screen) and damage calculation.
#[derive(Copy, Clone, Debug, Default)]
pub struct ComputedCombatStats {
    pub phy_atk_min: f32,
    pub phy_atk_max: f32,
    pub mag_atk_min: f32,
    pub mag_atk_max: f32,
    pub phy_def: f32,
    pub mag_def: f32,
    pub phy_abs: f32,
    pub mag_abs: f32,
    pub hit_rate: f32,
    pub parry_rate: f32,
    pub crit_ratio: f32,
    pub block_ratio: f32,
}

impl ComputedCombatStats {
    pub fn display_phy_atk_min(&self) -> u32 {
        self.phy_atk_min.round().max(1.0) as u32
    }
    pub fn display_phy_atk_max(&self) -> u32 {
        self.phy_atk_max.round().max(1.0) as u32
    }
    pub fn display_mag_atk_min(&self) -> u32 {
        self.mag_atk_min.round().max(1.0) as u32
    }
    pub fn display_mag_atk_max(&self) -> u32 {
        self.mag_atk_max.round().max(1.0) as u32
    }
    pub fn display_phy_def(&self) -> u16 {
        self.phy_def.round().clamp(0.0, u16::MAX as f32) as u16
    }
    pub fn display_mag_def(&self) -> u16 {
        self.mag_def.round().clamp(0.0, u16::MAX as f32) as u16
    }
    pub fn display_hit_rate(&self) -> u16 {
        self.hit_rate.round().clamp(0.0, u16::MAX as f32) as u16
    }
    pub fn display_parry_rate(&self) -> u16 {
        self.parry_rate.round().clamp(0.0, u16::MAX as f32) as u16
    }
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

/// Computes full player combat stats from base level/STR/INT (CGObjPC::InitBaseStats 0x005B4960),
/// all equipped items (with 5-bit variance and Plus), weapon mastery scaling, and active buffs/debuffs.
pub fn compute_character_combat_stats<'a>(
    level: u8,
    str_stat: u16,
    int_stat: u16,
    weapon_mastery_level: u8,
    equipped: impl IntoIterator<Item = (&'a RefItemData, u8, u64)>,
    mods: &CombatStatModifiers,
) -> ComputedCombatStats {
    let str_f = f32::from(str_stat);
    let int_f = f32::from(int_stat);
    let lvl_f = f32::from(level);

    // Base naked stats (0x005B4960 CGObjPC::InitBaseStats)
    let mut phy_atk_min = 0.306 * str_f;
    let mut phy_atk_max = 0.342 * str_f;
    let mut mag_atk_min = 0.490 * int_f;
    let mut mag_atk_max = 0.548 * int_f;
    let mut phy_def = 0.190 * str_f;
    let mut mag_def = 0.305 * int_f;
    let mut phy_abs = 0.0f32;
    let mut mag_abs = 0.0f32;
    let mut hit_rate = 10.0 + lvl_f;
    let mut parry_rate = 10.0 + lvl_f;
    let mut crit_ratio = 2.0f32;
    let mut block_ratio = 0.0f32;

    for (item, opt_level, variance) in equipped {
        let c = &item.combat;
        // Weapon attack / hit / crit
        if c.p_atk_max_l > 0.0 || c.p_atk_min_l > 0.0 {
            let var_pa = unpack_variance_5bit(variance, 4);
            let var_hr = unpack_variance_5bit(variance, 3);
            let var_cr = unpack_variance_5bit(variance, 6);
            phy_atk_min += calc_base_equip_stat(c.p_atk_min_l, c.p_atk_min_u, c.p_atk_inc, var_pa, opt_level);
            phy_atk_max += calc_base_equip_stat(c.p_atk_max_l, c.p_atk_max_u, c.p_atk_inc, var_pa, opt_level);
            hit_rate += calc_base_equip_stat(c.hr_l, c.hr_u, c.hr_inc, var_hr, opt_level);
            crit_ratio = calc_base_equip_stat(c.chr_l, c.chr_u, 0.0, var_cr, 0).max(crit_ratio);
        }
        if c.m_atk_max_l > 0.0 || c.m_atk_min_l > 0.0 {
            let var_ma = unpack_variance_5bit(variance, 5);
            mag_atk_min += calc_base_equip_stat(c.m_atk_min_l, c.m_atk_min_u, c.m_atk_inc, var_ma, opt_level);
            mag_atk_max += calc_base_equip_stat(c.m_atk_max_l, c.m_atk_max_u, c.m_atk_inc, var_ma, opt_level);
            if c.p_atk_max_l == 0.0 && c.hr_l > 0.0 {
                let var_hr = unpack_variance_5bit(variance, 3);
                hit_rate += calc_base_equip_stat(c.hr_l, c.hr_u, c.hr_inc, var_hr, opt_level);
            }
        }
        // Armor / Shield defense, parry, block
        if c.pd_l > 0.0 || c.pd_u > 0.0 {
            let var_pd = unpack_variance_5bit(variance, 3);
            phy_def += calc_base_equip_stat(c.pd_l, c.pd_u, c.pd_inc, var_pd, opt_level);
        }
        if c.md_l > 0.0 || c.md_u > 0.0 {
            let var_md = unpack_variance_5bit(variance, 4);
            mag_def += calc_base_equip_stat(c.md_l, c.md_u, c.md_inc, var_md, opt_level);
        }
        if c.er_l > 0.0 || c.er_u > 0.0 {
            let var_er = unpack_variance_5bit(variance, 5);
            parry_rate += calc_base_equip_stat(c.er_l, c.er_u, c.er_inc, var_er, opt_level);
        }
        if c.br_l > 0.0 || c.br_u > 0.0 {
            let var_br = unpack_variance_5bit(variance, 3);
            block_ratio += calc_base_equip_stat(c.br_l, c.br_u, 0.0, var_br, 0);
        }
        // Accessory physical/magical absorption
        if c.par_l > 0.0 || c.par_u > 0.0 {
            let var_par = unpack_variance_5bit(variance, 0);
            phy_abs += calc_base_equip_stat(c.par_l, c.par_u, c.par_inc, var_par, opt_level);
        }
        if c.mar_l > 0.0 || c.mar_u > 0.0 {
            let var_mar = unpack_variance_5bit(variance, 1);
            mag_abs += calc_base_equip_stat(c.mar_l, c.mar_u, c.mar_inc, var_mar, opt_level);
        }
    }

    // Weapon mastery display/attack scaling (1 + Mastery / 100.0, 0x005B6FD0)
    let mastery_mult = 1.0 + f32::from(weapon_mastery_level) / 100.0;
    phy_atk_min *= mastery_mult;
    phy_atk_max *= mastery_mult;
    mag_atk_min *= mastery_mult;
    mag_atk_max *= mastery_mult;

    // Apply active buff/debuff percentage and flat modifiers
    let phy_atk_scale = (1.0 + mods.phy_atk_pct / 100.0).max(0.1);
    let mag_atk_scale = (1.0 + mods.mag_atk_pct / 100.0).max(0.1);
    let phy_def_scale = (1.0 + mods.phy_def_pct / 100.0).max(0.1);
    let mag_def_scale = (1.0 + mods.mag_def_pct / 100.0).max(0.1);
    let parry_scale = (1.0 + mods.parry_rate_pct / 100.0).max(0.1);

    ComputedCombatStats {
        phy_atk_min: (phy_atk_min * phy_atk_scale).max(1.0),
        phy_atk_max: (phy_atk_max * phy_atk_scale).max(1.0),
        mag_atk_min: (mag_atk_min * mag_atk_scale).max(1.0),
        mag_atk_max: (mag_atk_max * mag_atk_scale).max(1.0),
        phy_def: ((phy_def + mods.phy_def_flat) * phy_def_scale).max(0.0),
        mag_def: ((mag_def + mods.mag_def_flat) * mag_def_scale).max(0.0),
        phy_abs: phy_abs.max(0.0),
        mag_abs: mag_abs.max(0.0),
        hit_rate: (hit_rate + mods.hit_rate_flat).max(1.0),
        parry_rate: ((parry_rate + mods.parry_rate_flat) * parry_scale).max(1.0),
        crit_ratio: (crit_ratio + mods.crit_flat).clamp(0.0, 100.0),
        block_ratio: (block_ratio + mods.block_flat).clamp(0.0, 95.0),
    }
}

/// Mirrors 0x00494080 CalcPhyStrBalance:
/// For PCs: `min((str_stat * 100.0) / (28.0 + 4.0 * max_level) / 100.0, 1.0)` clamped [0.1, 1.0].
pub fn calc_phy_str_balance(is_pc: bool, max_level: u8, str_stat: i32) -> f32 {
    if !is_pc {
        return 1.0;
    }
    let denom = 28.0 + 4.0 * f32::from(max_level.max(1));
    ((str_stat as f32) / denom).clamp(0.1, 1.0)
}

/// Mirrors 0x00494140 CalcMagIntBalance:
/// For PCs: `min((int_stat * 100.0) / (28.0 + 4.0 * max_level) / 100.0, 1.0)` clamped [0.1, 1.0].
pub fn calc_mag_int_balance(is_pc: bool, max_level: u8, int_stat: i32) -> f32 {
    if !is_pc {
        return 1.0;
    }
    let denom = 28.0 + 4.0 * f32::from(max_level.max(1));
    ((int_stat as f32) / denom).clamp(0.1, 1.0)
}

/// Mirrors 0x004938F0 CalcLevelDiffBonus:
/// `1.0 + clamp(attacker_level - target_level, -20, 20) * 0.02`
pub fn calc_level_diff_bonus(attacker_level: i32, target_level: i32) -> f32 {
    let diff = (attacker_level - target_level).clamp(-20, 20);
    1.0 + (diff as f32) * 0.02
}

/// Mirrors 0x00493970 CalcAttackParryRatio:
/// Controls where the attack roll lands inside [min_atk, max_atk] based on HitRate vs ParryRate.
pub fn calc_attack_parry_ratio(hit_rate: f32, parry_rate: f32, attacker_level: i32, target_level: i32) -> f32 {
    let lvl_factor = 1.0 + ((attacker_level - target_level).clamp(-20, 20) as f32) * 0.01;
    let denom = (hit_rate + parry_rate).max(1.0);
    ((hit_rate / denom) * lvl_factor).clamp(0.05, 0.95)
}

/// Input bundle for the 11-stage ordinary physical & magical damage pipelines (0x00495670 / 0x00495B30).
#[derive(Copy, Clone, Debug)]
pub struct OrdinaryDamageInput {
    pub rolled_v: f32,
    pub flags: u8,
    pub skill_flat_add: u32,
    pub target_def: f32,
    pub target_abs: f32,
    pub desc_pct: u32,
    pub avatar_bonus_pct: f32,
    pub class_party_bonus_pct: f32,
    pub target_coeff: f32,
    pub event_global_mult: f32,
    pub berserk_bonus_p189: f32,
    pub attacker_level: i32,
    pub target_level: i32,
    pub attacker_balance: f32,
}

impl Default for OrdinaryDamageInput {
    fn default() -> Self {
        Self {
            rolled_v: 0.0,
            flags: HIT_FLAG_NONE,
            skill_flat_add: 0,
            target_def: 0.0,
            target_abs: 0.0,
            desc_pct: 100,
            avatar_bonus_pct: 0.0,
            class_party_bonus_pct: 0.0,
            target_coeff: 1.0,
            event_global_mult: 1.0,
            berserk_bonus_p189: 0.0,
            attacker_level: 1,
            target_level: 1,
            attacker_balance: 1.0,
        }
    }
}

/// Exact 11-stage Ordinary Physical Damage pipeline (0x00495670).
pub fn calc_ordinary_physical_damage(input: &OrdinaryDamageInput) -> u32 {
    let mut v = input.rolled_v.max(1.0);
    if (input.flags & HIT_FLAG_SKILL_FLAT_ADD) != 0 {
        v += input.skill_flat_add as f32;
    }

    let mut d = if (input.flags & HIT_FLAG_BYPASS_DEF_ABS) != 0 {
        v
    } else {
        let abs_factor = (1.0 - input.target_abs / 100.0).clamp(0.05, 1.0);
        let after_abs = v * abs_factor;
        let after_def = after_abs - input.target_def;
        after_def.max(v * 0.10)
    };

    // Skill descriptor power % (default 100)
    d *= (input.desc_pct.max(1) as f32) / 100.0;

    // Balance & level difference
    d *= input.attacker_balance.clamp(0.1, 1.5);
    d *= calc_level_diff_bonus(input.attacker_level, input.target_level);

    // Avatar / class / party / target / global modifiers
    d *= (1.0 + input.avatar_bonus_pct / 100.0).max(0.1);
    d *= (1.0 + input.class_party_bonus_pct / 100.0).max(0.1);
    let t_coeff = if input.target_coeff > 0.0 { input.target_coeff } else { 1.0 };
    d *= t_coeff;
    let g_mult = if input.event_global_mult > 0.0 { input.event_global_mult } else { 1.0 };
    d *= g_mult;

    // Physical-ONLY Critical 2.0x doubling
    if (input.flags & HIT_FLAG_CRITICAL) != 0 {
        d *= 2.0;
    }

    // Berserk multiplier: P(A,189) + 2.0
    if (input.flags & HIT_FLAG_BERSERK) != 0 {
        d *= 2.0 + input.berserk_bonus_p189;
    }

    d.round().max(1.0) as u32
}

/// Exact 11-stage Ordinary Magical Damage pipeline (0x00495B30).
/// NOTE: HIT_FLAG_CRITICAL has NO effect in magical damage (binary-verified).
pub fn calc_ordinary_magical_damage(input: &OrdinaryDamageInput) -> u32 {
    let v = (input.rolled_v + input.skill_flat_add as f32).max(1.0);

    let mut d = if (input.flags & HIT_FLAG_BYPASS_DEF_ABS) != 0 {
        v
    } else {
        let abs_factor = (1.0 - input.target_abs / 100.0).clamp(0.05, 1.0);
        let after_abs = v * abs_factor;
        let after_def = after_abs - input.target_def;
        after_def.max(v * 0.10)
    };

    d *= (input.desc_pct.max(1) as f32) / 100.0;
    d *= input.attacker_balance.clamp(0.1, 1.5);
    d *= calc_level_diff_bonus(input.attacker_level, input.target_level);
    d *= (1.0 + input.avatar_bonus_pct / 100.0).max(0.1);
    d *= (1.0 + input.class_party_bonus_pct / 100.0).max(0.1);
    let t_coeff = if input.target_coeff > 0.0 { input.target_coeff } else { 1.0 };
    d *= t_coeff;
    let g_mult = if input.event_global_mult > 0.0 { input.event_global_mult } else { 1.0 };
    d *= g_mult;

    // Berserk applies to magical too; Critical does NOT.
    if (input.flags & HIT_FLAG_BERSERK) != 0 {
        d *= 2.0 + input.berserk_bonus_p189;
    }

    d.round().max(1.0) as u32
}

/// SnowShield MP absorption (0x00DC9D60 = 1.5f MP per 1 HP absorbed).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct SnowShieldOutcome {
    pub hp_damage_final: u32,
    pub mp_drained: u32,
}

pub fn apply_snow_shield(incoming_hp_damage: u32, absorb_pct: f32, current_mp: u32) -> SnowShieldOutcome {
    if incoming_hp_damage == 0 || absorb_pct <= 0.0 || current_mp == 0 {
        return SnowShieldOutcome {
            hp_damage_final: incoming_hp_damage,
            mp_drained: 0,
        };
    }
    let clamped_pct = absorb_pct.clamp(0.0, 95.0) / 100.0;
    let desired_absorb = ((incoming_hp_damage as f32) * clamped_pct).round() as u32;
    let max_absorbable_by_mp = ((current_mp as f32) / SNOW_SHIELD_MP_RATIO).floor() as u32;
    let actual_absorb = desired_absorb.min(max_absorbable_by_mp).min(incoming_hp_damage);
    let mp_drained = ((actual_absorb as f32) * SNOW_SHIELD_MP_RATIO)
        .round()
        .min(current_mp as f32) as u32;
    SnowShieldOutcome {
        hp_damage_final: incoming_hp_damage.saturating_sub(actual_absorb),
        mp_drained,
    }
}

/// Mirrors 0x005B4860 Mastery Gap multipliers:
/// `gap = char_level - highest_mastery` (clamped [-9, 9])
/// `exp_mult = clamp(1.0 - 0.1 * gap, 0.1, 1.9)`
/// `sp_mult  = clamp(1.0 + 0.1 * gap, 0.1, 1.9)`
pub fn calc_mastery_gap_multipliers(char_level: u8, highest_mastery: u8) -> (f32, f32) {
    let gap = (i32::from(char_level) - i32::from(highest_mastery)).clamp(-9, 9) as f32;
    let exp_mult = (1.0 - 0.1 * gap).clamp(0.1, 1.9);
    let sp_mult = (1.0 + 0.1 * gap).clamp(0.1, 1.9);
    (exp_mult, sp_mult)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variance_and_base_equip_stat_scaling() {
        // Variance slot 4 = 31 (max), Plus = +5, inc = 2.4
        let variance: u64 = 31u64 << (4 * 5);
        assert_eq!(unpack_variance_5bit(variance, 4), 31);
        let stat = calc_base_equip_stat(16.0, 17.0, 2.4, 31, 5);
        assert!((stat - (17.0 + 12.0)).abs() < 0.001);
    }

    #[test]
    fn physical_crit_doubles_but_magical_crit_does_not() {
        let base = OrdinaryDamageInput {
            rolled_v: 100.0,
            target_def: 20.0,
            target_abs: 0.0,
            desc_pct: 100,
            attacker_level: 10,
            target_level: 10,
            attacker_balance: 1.0,
            ..Default::default()
        };
        let phy_norm = calc_ordinary_physical_damage(&base);
        let phy_crit = calc_ordinary_physical_damage(&OrdinaryDamageInput {
            flags: HIT_FLAG_CRITICAL,
            ..base
        });
        assert_eq!(phy_norm, 80);
        assert_eq!(phy_crit, 160);

        let mag_norm = calc_ordinary_magical_damage(&base);
        let mag_crit = calc_ordinary_magical_damage(&OrdinaryDamageInput {
            flags: HIT_FLAG_CRITICAL,
            ..base
        });
        assert_eq!(mag_norm, 80);
        assert_eq!(mag_crit, 80);
    }

    #[test]
    fn snow_shield_drains_1_5x_mp() {
        let out = apply_snow_shield(100, 40.0, 200);
        assert_eq!(out.hp_damage_final, 60);
        assert_eq!(out.mp_drained, 60);

        // Low MP caps absorption
        let low = apply_snow_shield(100, 50.0, 30);
        assert_eq!(low.hp_damage_final, 80);
        assert_eq!(low.mp_drained, 30);
    }

    #[test]
    fn mastery_gap_9_gives_10pct_exp_and_190pct_sp() {
        let (exp_m, sp_m) = calc_mastery_gap_multipliers(20, 11);
        assert!((exp_m - 0.1).abs() < 0.001);
        assert!((sp_m - 1.9).abs() < 0.001);
        let (exp_0, sp_0) = calc_mastery_gap_multipliers(20, 20);
        assert!((exp_0 - 1.0).abs() < 0.001);
        assert!((sp_0 - 1.0).abs() < 0.001);
    }
}
