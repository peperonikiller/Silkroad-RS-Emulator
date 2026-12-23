//! Alchemy rolls, protections and packed variance. These combine the
//! project's existing server failure model with 1.696 client item data
//! and documented local balance choices.

/// Failure bitflags matching CEnchant_Reinforce::OnFailure (0x005EB6E0).
pub const ENCHANT_FAIL_MAXDUR_LOSS: u32 = 0x02;
pub const ENCHANT_FAIL_OPT_RESET: u32 = 0x08;
pub const ENCHANT_FAIL_DESTROY: u32 = 0x10;
pub const ENCHANT_FAIL_DOWNGRADE: u32 = 0x80;

/// Protection stone flags present on the target item (`_RefMagicOpt` FourCCs).
#[derive(Copy, Clone, Debug, Default)]
pub struct ReinforceProtection {
    /// `'atha'` (0x61746861 — MATTR_ATHANASIA / Immortal): blocks item destruction (0x10).
    pub has_immortal: bool,
    /// `'soli'` (0x736F6C69 — MATTR_SOLID / Steady): blocks max durability penalty (0x02).
    pub has_steady: bool,
    /// `'astr'` (0x61737472 — MATTR_ASTRAL / Astral): retains +4 or +5 on failure.
    pub has_astral: bool,
    /// `'luck'` (0x6C75636B — MATTR_LUCK / Lucky): grants +1% base probability.
    pub has_lucky: bool,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ReinforceFailureOutcome {
    pub fail_mask: u32,
    pub new_opt_level: u8,
    pub destroyed: bool,
    /// Legacy server penalty code. The 1.696 agent rolls a MATTR_DEC_MAXDUR
    /// option on the matching failure flag.
    pub max_dur_penalty: u8,
    pub consumed_immortal: bool,
    pub consumed_steady: bool,
    pub consumed_astral: bool,
}

/// 1.696 Media item columns 120, 122 and 124 each carry four rates in
/// big-endian order. Param1 describes the target category or powder degree.
/// The last byte anchors the server's extrapolation beyond +12.
pub fn unpack_reinforce_prob_from_params(params: &[isize; 4], cur_opt_level: u8) -> u8 {
    let index = usize::from(cur_opt_level.min(11));
    (params[1 + index / 4] as u32).to_be_bytes()[index % 4]
}

/// Local classic balance. Add the item rates, Lucky and active bonuses,
/// then halve the combined +12 rate for each further step. The client
/// has no packed rates past +12. Keep fractions for the actual roll.
pub fn reinforce_chance_basis_points(
    elixir_params: &[isize; 4],
    lucky_powder_params: Option<&[isize; 4]>,
    cur_opt_level: u8,
    has_lucky_stone: bool,
    player_alchemy_bonus_pct: i32,
    server_alchemy_bonus_pct: i32,
) -> u16 {
    let mut prob = i32::from(unpack_reinforce_prob_from_params(elixir_params, cur_opt_level));
    if let Some(powder) = lucky_powder_params {
        prob += i32::from(unpack_reinforce_prob_from_params(powder, cur_opt_level));
    }
    let percent = prob
        .saturating_add(i32::from(has_lucky_stone))
        .saturating_add(player_alchemy_bonus_pct)
        .saturating_add(server_alchemy_bonus_pct)
        .clamp(0, 100);
    (percent as u16 * 100)
        .checked_shr(u32::from(cur_opt_level.saturating_sub(11)))
        .unwrap_or(0)
}

/// Whole percent for display. Rolls use `reinforce_chance_basis_points`.
pub fn calc_reinforce_success_prob(
    elixir_params: &[isize; 4],
    lucky_powder_params: Option<&[isize; 4]>,
    cur_opt_level: u8,
    has_lucky_stone: bool,
    player_alchemy_bonus_pct: i32,
    server_alchemy_bonus_pct: i32,
) -> u8 {
    (reinforce_chance_basis_points(
        elixir_params,
        lucky_powder_params,
        cur_opt_level,
        has_lucky_stone,
        player_alchemy_bonus_pct,
        server_alchemy_bonus_pct,
    ) / 100) as u8
}

/// Mirrors CEnchant_Reinforce::OnFailure (0x005EB6E0):
/// - `roll_100` is `rand() % 100` (0..99).
/// - 1.696 SN_ITEM_ETC_ARCHEMY_MAGICSTONE_ASTRAL_TT_DESC retains +4 at +4,
///   and +5 thereafter. Pass the base grade, excluding advanced elixir.
/// - When `use_astral_floor == false` (ISROR-Rigid behavior at `0x005EB7AA..0x005EB7B3`),
///   Astral is consumed and `opt` still resets to `0`.
pub fn resolve_reinforce_failure(
    cur_opt_level: u8,
    roll_100: u8,
    is_indestructible: bool,
    prot: ReinforceProtection,
    use_astral_floor: bool,
) -> ReinforceFailureOutcome {
    let mut fail_mask = ENCHANT_FAIL_OPT_RESET;
    let mut consumed_immortal = false;
    let mut consumed_steady = false;
    let mut consumed_astral = false;

    if cur_opt_level >= 5 {
        if roll_100 < 50 {
            if !is_indestructible {
                fail_mask |= ENCHANT_FAIL_DESTROY;
            }
        } else {
            fail_mask |= ENCHANT_FAIL_MAXDUR_LOSS;
        }
    }

    if (fail_mask & ENCHANT_FAIL_DESTROY) != 0 && prot.has_immortal {
        fail_mask &= !ENCHANT_FAIL_DESTROY;
        consumed_immortal = true;
    }
    if (fail_mask & ENCHANT_FAIL_MAXDUR_LOSS) != 0 && prot.has_steady {
        fail_mask &= !ENCHANT_FAIL_MAXDUR_LOSS;
        consumed_steady = true;
    }

    if (fail_mask & ENCHANT_FAIL_DESTROY) != 0 {
        return ReinforceFailureOutcome {
            fail_mask,
            new_opt_level: 0,
            destroyed: true,
            max_dur_penalty: 0,
            consumed_immortal,
            consumed_steady,
            consumed_astral,
        };
    }

    let max_dur_penalty = if (fail_mask & ENCHANT_FAIL_MAXDUR_LOSS) != 0 {
        3
    } else {
        0
    };

    let new_opt_level = if cur_opt_level == 0 {
        fail_mask &= !ENCHANT_FAIL_OPT_RESET;
        0
    } else if cur_opt_level >= 4 && prot.has_astral {
        consumed_astral = true;
        if use_astral_floor {
            fail_mask &= !ENCHANT_FAIL_OPT_RESET;
            if cur_opt_level > 5 {
                fail_mask |= ENCHANT_FAIL_DOWNGRADE;
            }
            cur_opt_level.min(5)
        } else {
            0
        }
    } else {
        0
    };

    ReinforceFailureOutcome {
        fail_mask,
        new_opt_level,
        destroyed: false,
        max_dur_penalty,
        consumed_immortal,
        consumed_steady,
        consumed_astral,
    }
}

/// Attribute Stone assimilation outcome (CEnchant_EnchantAttrStone 0x005EF540).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AssimilationOutcome {
    ProtectedByApe,
    None,
    CorruptAttrSlot(u8),
    CorruptMagicSlot(u8),
}

/// Resolves whether an Attribute Stone triggers assimilation on another white stat or blue option.
pub fn resolve_attr_stone_assimilation(
    has_mattr_ape: bool,
    target_attr_slot: u8,
    attr_slot_count: u8,
    magic_opt_count: u8,
    rand_val: u32,
) -> AssimilationOutcome {
    if has_mattr_ape {
        return AssimilationOutcome::ProtectedByApe;
    }
    let total = u32::from(attr_slot_count) + u32::from(magic_opt_count);
    if total == 0 {
        return AssimilationOutcome::None;
    }
    let r = (rand_val % total) as u8;
    if r < attr_slot_count {
        if r == target_attr_slot {
            AssimilationOutcome::None
        } else {
            AssimilationOutcome::CorruptAttrSlot(r)
        }
    } else {
        AssimilationOutcome::CorruptMagicSlot(r - attr_slot_count)
    }
}

/// Packs a 5-bit variance value (0..31) into the equipment `u64` variance bitfield.
pub fn pack_variance_5bit(variance: u64, stat_index: u8, val5bit: u8) -> u64 {
    let shift = u64::from(stat_index) * 5;
    let cleared = variance & !(0x1Fu64 << shift);
    cleared | ((u64::from(val5bit.min(31))) << shift)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn big_endian_param_unpacking_matches_0x5e8410() {
        let params: [isize; 4] = [0x06000000, 0x64503C28, 0x1E140F0A, 0x05030201];
        assert_eq!(unpack_reinforce_prob_from_params(&params, 0), 100);
        assert_eq!(unpack_reinforce_prob_from_params(&params, 1), 80);
        assert_eq!(unpack_reinforce_prob_from_params(&params, 2), 60);
        assert_eq!(unpack_reinforce_prob_from_params(&params, 3), 40);
        assert_eq!(unpack_reinforce_prob_from_params(&params, 4), 30);
        assert_eq!(unpack_reinforce_prob_from_params(&params, 11), 1);
        assert_eq!(unpack_reinforce_prob_from_params(&params, 14), 1);
    }

    #[test]
    fn packed_powder_variants_are_distinct_and_ultimate_rates_keep_fractions() {
        let elixir = [100663296, 841489939, 286331153, 286002188];
        let standard = [1, 1009262098, 303174162, 303174162];
        let restricted = [1, 840832008, 134744072, 134744072];
        let chance = |level, powder| reinforce_chance_basis_points(&elixir, powder, level, false, 0, 0);
        assert_eq!(chance(0, None), 5_000);
        assert_eq!(chance(0, Some(&standard)), 10_000);
        assert_eq!(chance(3, Some(&standard)), 3_700);
        assert_eq!(chance(3, Some(&restricted)), 2_700);
        assert_eq!(chance(11, Some(&standard)), 3_000);
        assert_eq!(chance(12, Some(&standard)), 1_500);
        assert_eq!(chance(13, Some(&standard)), 750);
        assert_eq!(chance(14, Some(&standard)), 375);
        assert_eq!(chance(u8::MAX, None), 0);
        assert_eq!(
            calc_reinforce_success_prob(&elixir, Some(&restricted), 6, true, 5, 2),
            33
        );
    }

    #[test]
    fn failure_stones_immortal_steady_astral_work_accurately() {
        // +5 fail with roll 10 (<50 -> destroy) + Immortal + Astral.
        let prot = ReinforceProtection {
            has_immortal: true,
            has_steady: false,
            has_astral: true,
            has_lucky: false,
        };
        let out = resolve_reinforce_failure(5, 10, false, prot, true);
        assert!(!out.destroyed);
        assert!(out.consumed_immortal);
        assert!(out.consumed_astral);
        assert_eq!(out.new_opt_level, 5);
        assert_eq!(out.fail_mask, 0);
        let four = resolve_reinforce_failure(4, 10, false, prot, true);
        assert_eq!(four.new_opt_level, 4);
        assert!(four.consumed_astral && !four.consumed_immortal);
        let above = resolve_reinforce_failure(9, 10, false, prot, true);
        assert_eq!(above.new_opt_level, 5);
        assert_eq!(above.fail_mask, ENCHANT_FAIL_DOWNGRADE);

        // Exact ISROR quirk check: astral_keep_plus4 = false resets to 0
        let out_isror = resolve_reinforce_failure(5, 10, false, prot, false);
        assert!(out_isror.consumed_astral);
        assert_eq!(out_isror.new_opt_level, 0);

        // +5 fail with roll 75 (>=50 -> maxdur -3) without Steady
        let out_dur = resolve_reinforce_failure(5, 75, false, ReinforceProtection::default(), true);
        assert!(!out_dur.destroyed);
        assert_eq!(out_dur.max_dur_penalty, 3);
        assert_eq!(out_dur.new_opt_level, 0);
    }

    #[test]
    fn attr_stone_ape_protection_and_variance_pack() {
        assert_eq!(
            resolve_attr_stone_assimilation(true, 0, 5, 4, 2),
            AssimilationOutcome::ProtectedByApe
        );
        let v = pack_variance_5bit(0, 4, 27);
        assert_eq!(crate::combat_engine::unpack_variance_5bit(v, 4), 27);
    }
}
