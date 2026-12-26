use super::*;
use crate::game::status::{build_skill_buff, tests::dummy_skill};
use silkroad_data::skilldata::SkillType;
use silkroad_data::skilldata::RefSkillData;

fn asks(names: &[&str], mut params: Vec<SkillParam>) -> RefSkillData {
    params.extend(names.iter().map(|name| SkillParam::GetValue((*name).into())));
    dummy_skill(SkillType::Action, params)
}

fn trained(values: &[(&str, u32)]) -> ActiveStatusEffects {
    ActiveStatusEffects {
        attack_values: values.iter().map(|&(name, value)| (name.into(), value)).collect(),
        ..Default::default()
    }
}

#[test]
fn a_value_counts_only_for_skills_that_ask() {
    let status = trained(&[("WIMD", 20), ("WIRU", 50), ("E2AH", 39), ("BSHP", 100), ("DTDR", 100), ("SAAA", 7)]);
    let spell = asks(&["WIMD", "WIRU"], vec![]);
    assert_eq!((saved_mp(&status, &spell), reach(Some(&status), &spell)), (20, 50.0));
    assert_eq!((hit_rate(Some(&status), &spell), drain(Some(&status), &spell)), (0.0, 0));
    assert_eq!(hit_rate(Some(&status), &asks(&["E2AH"], vec![])), 39.0);
    assert_eq!(longer(&status, &asks(&["DTDR"], vec![])), 100);
    assert_eq!(chaos(&status, &asks(&["SAAA"], vec![])), 7);
    assert_eq!((reach(None, &spell), drain(None, &spell)), (0.0, 0));
    assert_eq!(crate::game::toggles::mp_cost(&status, &spell, 200), 160);
    assert_eq!(crate::game::toggles::mp_cost(&status, &asks(&[], vec![]), 200), 200);
}

#[test]
fn heals_grow_after_the_weapon_was_added() {
    let mut cleric = trained(&[("HLRU", 20)]);
    cleric.weapon_attack = [0.0, 100.0];
    let heal = asks(&["HLRU"], vec![SkillParam::MWHH(150)]);
    assert_eq!(crate::game::hostility::heal_amount(&heal, Some(&cleric), 850, 10), (1_200, 10));
    assert_eq!(crate::game::hostility::heal_amount(&heal, None, 850, 10), (850, 10));
}

#[test]
fn a_dagger_strikes_harder_only_out_of_hiding() {
    let mut rogue = trained(&[("DGAA", 500)]);
    let stab = asks(&["DGAA"], vec![]);
    assert_eq!(ambush(Some(&rogue), &stab), 0.0);
    rogue.ambush = true;
    assert_eq!(ambush(Some(&rogue), &stab), 500.0);
    assert_eq!(ambush(Some(&rogue), &asks(&[], vec![])), 0.0);
}

#[test]
fn blessings_and_poisoned_blades_take_the_values_of_the_caster() {
    let caster = trained(&[("HLFS", 17), ("HLBP", 149), ("RPDU", 1_000), ("RPTU", 150), ("RPBU", 4_000)]).attack_values;
    let strength = asks(&["HLFS"], vec![SkillParam::Duration(1_800_000), SkillParam::Extension { tag: "stri".into(), values: vec![51, 50] }]);
    let mut buff = build_skill_buff(&strength, 1, 1, 1);
    let before = buff.mods.strength.0;
    improve(&mut buff, &strength, &caster);
    assert_eq!((buff.mods.strength.0, buff.mods.phy_def_flat), (before + 17, 0.0));

    let blade = asks(&["RPDU", "RPTU", "RPBU"], vec![SkillParam::Duration(12_000)]);
    let mut buff = build_skill_buff(&blade, 1, 1, 1);
    buff.imbue_states = vec![(BadStatusType::Poison, 20, 200, 12_000, 1_964), (BadStatusType::Burn, 20, 10, 10_000, 5)];
    improve(&mut buff, &blade, &caster);
    assert_eq!(buff.remaining_ms, 16_000);
    assert_eq!(buff.imbue_states, [(BadStatusType::Poison, 20, 255, 12_000, 2_964), (BadStatusType::Burn, 20, 10, 10_000, 5)]);
}

/// Every value has a passive that sets it and a skill that asks for it, and the
/// server reads both. The poisoned blade really carries its poison.
#[test]
#[ignore = "requires local Media.pk2"]
fn packed_passives_reach_their_skills() {
    let skills = crate::world::packed_test_skills();
    let set = values(skills.iter().filter(|skill| skill.id.starts_with("SKILL_EU_") && matches!(skill.type_, SkillType::Passive)));
    for name in NAMES {
        assert!(set.get(name).is_some_and(|&value| value > 0), "nobody sets {name}");
        assert!(skills.iter().any(|skill| skill.id.starts_with("SKILL_EU_") && gain(&set, skill, name) > 0), "nobody asks for {name}");
    }
    assert_eq!((set["HLRU"], set["WIMD"], set["WIRU"], set["DTDR"]), (20, 20, 50, 100));
    let blade = skills.iter().find(|skill| skill.id == "SKILL_EU_ROG_POISONA_BLADE_A_01").unwrap();
    let mut buff = build_skill_buff(blade, 1, 1, 1);
    let old = buff.imbue_states.clone();
    improve(&mut buff, blade, &set);
    assert!(buff.is_imbue && !old.is_empty() && buff.imbue_states[0].4 > old[0].4, "{old:?} {:?}", buff.imbue_states);
    let division = skills.iter().find(|skill| skill.id == "SKILL_EU_CLERIC_RECOVERYA_GROUP_A_01").unwrap();
    assert_eq!(crate::game::pulses::seeks_weakest(division), Some(250));
    let hymn = skills.iter().find(|skill| skill.id == "SKILL_EU_CLERIC_HEALA_CYCLE_A_01").unwrap();
    assert_eq!(crate::game::pulses::seeks_weakest(hymn), None);
}
