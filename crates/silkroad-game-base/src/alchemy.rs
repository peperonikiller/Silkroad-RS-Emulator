//! Alchemy, Reinforcement, Protection Stones, Attribute Assimilation & Variance engine
//! recovered from SR_GameServer.exe Phase 1X-A (0x005E8410..0x005EF620).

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
    /// `'astr'` (0x61737472 — MATTR_ASTRAL / Astral): prevents reset below +4 on classic/v1.696.
    pub has_astral: bool,
    /// `'luck'` (0x6C75636B — MATTR_LUCK / Lucky): grants +1% base probability.
    pub has_lucky: bool,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ReinforceFailureOutcome {
    pub fail_mask: u32,
    pub new_opt_level: u8,
    pub destroyed: bool,
    pub max_dur_penalty: u8,
    pub consumed_immortal: bool,
    pub consumed_steady: bool,
    pub consumed_astral: bool,
}

/// Mirrors CEnchant_Reinforce::_GetProbFromItemParam (0x005E8410):
/// Unpacks the big-endian 8-bit reinforcement probability for `cur_opt_level`
/// from `_RefObjItem::Param1..Param3` (`params[0..3]`).
pub fn unpack_reinforce_prob_from_params(params: &[isize; 4], cur_opt_level: u8) -> u8 {
    let param_idx = ((cur_opt_level as usize) / 4).min(2); // 0->Param1, 1->Param2, 2->Param3
    let sub_byte = if cur_opt_level >= 12 {
        3
    } else {
        (cur_opt_level % 4) as u32
    };
    let shift = (3 - sub_byte) * 8;
    let raw = params[param_idx] as u32;
    ((raw >> shift) & 0xFF) as u8
}

/// Mirrors CEnchant_Reinforce::CalcBaseProb (0x005E8500) + CalcSuccessProb (0x005E9670)
/// + Forge clamp [10, 100] (0x005EB919).
pub fn calc_reinforce_success_prob(
    elixir_params: &[isize; 4],
    lucky_powder_params: Option<&[isize; 4]>,
    cur_opt_level: u8,
    has_lucky_stone: bool,
    player_alchemy_bonus_pct: i32,
    server_alchemy_bonus_pct: i32,
) -> u8 {
    let mut prob = i32::from(unpack_reinforce_prob_from_params(elixir_params, cur_opt_level));
    if let Some(powder) = lucky_powder_params {
        if prob < 100 {
            prob += i32::from(unpack_reinforce_prob_from_params(powder, cur_opt_level));
        }
    }
    if prob < 100 && has_lucky_stone {
        prob += 1;
    }
    prob += player_alchemy_bonus_pct;
    if prob < 100 {
        prob += server_alchemy_bonus_pct;
    }
    prob.clamp(10, 100) as u8
}

/// Mirrors CEnchant_Reinforce::OnFailure (0x005EB6E0):
/// - `roll_100` is `rand() % 100` (0..99).
/// - When `astral_keep_plus4 == true` (iSRO v1.696 standard), consuming Astral at `opt >= 4` keeps `+4`.
/// - When `astral_keep_plus4 == false` (exact ISROR-Rigid binary quirk at `0x005EB7AA..0x005EB7B3`),
///   Astral is consumed and `opt` still resets to `0`.
pub fn resolve_reinforce_failure(
    cur_opt_level: u8,
    roll_100: u8,
    is_indestructible: bool,
    prot: ReinforceProtection,
    astral_keep_plus4: bool,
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
        if astral_keep_plus4 { 4 } else { 0 }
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
        // Param1 = 0x64_50_3C_28 -> +0:100%, +1:80%, +2:60%, +3:40%
        // Param2 = 0x1E_14_0F_0A -> +4:30%,  +5:20%, +6:15%, +7:10%
        let params: [isize; 4] = [0x64503C28, 0x1E140F0A, 0x05030201, 0];
        assert_eq!(unpack_reinforce_prob_from_params(&params, 0), 100);
        assert_eq!(unpack_reinforce_prob_from_params(&params, 1), 80);
        assert_eq!(unpack_reinforce_prob_from_params(&params, 2), 60);
        assert_eq!(unpack_reinforce_prob_from_params(&params, 3), 40);
        assert_eq!(unpack_reinforce_prob_from_params(&params, 4), 30);
        assert_eq!(unpack_reinforce_prob_from_params(&params, 11), 1);
        assert_eq!(unpack_reinforce_prob_from_params(&params, 14), 1);
    }

    #[test]
    fn failure_stones_immortal_steady_astral_work_accurately() {
        // +5 fail with roll 10 (<50 -> destroy) + Immortal + Astral (v1.696 keep +4)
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
        assert_eq!(out.new_opt_level, 4);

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
