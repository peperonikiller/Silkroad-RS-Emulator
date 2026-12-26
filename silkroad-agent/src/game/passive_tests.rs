use super::*;
use crate::game::combat_stats::build_character_stats_message;
use crate::world::{packed_test_items, packed_test_skills};
use silkroad_game_base::{Item, ItemTypeData, MainInventorySlot, Stats};

fn slot(raw: u8) -> MainInventorySlot {
    MainInventorySlot::from_raw(raw).unwrap()
}

fn equip(inv: &mut PlayerInventory, raw: u8, id: u32) {
    inv.set_item(
        slot(raw),
        Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference: packed_test_items().find_id(id).unwrap(),
            type_data: ItemTypeData::Equipment {
                upgrade_level: 0,
                durability: None,
            },
            variance: None,
        },
    )
    .unwrap();
}

fn book(ids: &[u32]) -> SkillBook {
    let ranks: Vec<_> = ids
        .iter()
        .map(|&id| {
            let s = packed_test_skills().find_id(id).unwrap();
            (s.group, s.level)
        })
        .collect();
    SkillBook::new(&ranks)
}

#[test]
#[ignore = "requires the local 1.696 Media pack"]
fn passive_equipment_switch_wear_repair_and_snapshot() {
    let index = index_skills(packed_test_skills());
    let learned = book(&[7315, 7522, 7890]);
    let level = Leveled::new(40, 40);
    let points = StatPoints::new(Stats::new_preallocated(40, 40), 0);
    let mut inv = PlayerInventory::for_test(22);
    let mut status = ActiveStatusEffects::default();
    let mut check = |inv: &PlayerInventory, expected, defense, critical| {
        update_passives(&index, &learned, inv, &level, &points, &mut status);
        assert_eq!(status.passives.iter().map(|s| s.skill_id).collect::<Vec<_>>(), expected);
        assert_eq!(status.aggregate_modifiers().crit_flat, critical);
        let stats = |effects| build_character_stats_message(40, &points, Some(inv), None, effects);
        assert_eq!(stats(Some(&status)).phys_defense, stats(None).phys_defense + defense);
    };
    equip(&mut inv, 17, 10775);
    check(&inv, vec![], 0u16, 0.);
    equip(&mut inv, 6, 10775);
    check(&inv, vec![7315], 3, 0.);
    check(&inv, vec![7315], 3, 0.);
    assert!(inv.set_durability(slot(6), 0));
    check(&inv, vec![], 0, 0.);
    assert!(inv.set_durability(slot(6), 1));
    check(&inv, vec![7315], 3, 0.);
    equip(&mut inv, 6, 10731);
    check(&inv, vec![7522], 0, 2.);
    equip(&mut inv, 6, 10732);
    check(&inv, vec![7890], 5, 0.);
    inv.remove_from_slot(slot(6));
    check(&inv, vec![], 0, 0.);
}

#[test]
#[ignore = "requires the local 1.696 Media pack"]
fn passive_equipment_essential_cleric_pair_and_shield() {
    let index = index_skills(packed_test_skills());
    let learned = book(&[10296, 10313, 10094, 10277]);
    let level = Leveled::new(40, 40);
    let points = StatPoints::new(Stats::new_preallocated(40, 40), 0);
    let mut inv = PlayerInventory::for_test(22);
    let mut status = ActiveStatusEffects::default();
    let mut check = |inv: &PlayerInventory, expected: &[u32], physical: u16, magical: u16| {
        update_passives(&index, &learned, inv, &level, &points, &mut status);
        let mut active: Vec<_> = status.passives.iter().map(|s| s.skill_id).collect();
        active.sort_unstable();
        assert_eq!(active, expected);
        let stats = |effects| build_character_stats_message(40, &points, Some(inv), None, effects);
        assert_eq!(stats(Some(&status)).phys_defense, stats(None).phys_defense + physical);
        assert_eq!(stats(Some(&status)).mag_defense, stats(None).mag_defense + magical);
    };
    equip(&mut inv, 6, 10737);
    check(&inv, &[], 0, 0);
    equip(&mut inv, 1, 11465);
    check(&inv, &[10094], 0, 0);
    equip(&mut inv, 1, 11462);
    check(&inv, &[10277, 10296, 10313], 9, 25);
    equip(&mut inv, 5, 11461);
    check(&inv, &[], 0, 0);
    inv.remove_from_slot(slot(5));
    equip(&mut inv, 6, 10734);
    check(&inv, &[], 0, 0);
    inv.remove_from_slot(slot(6));
    check(&inv, &[], 0, 0);

    let chinese = book(&[39]);
    for (id, block) in [(10738, 0.), (251, 2.)] {
        equip(&mut inv, 7, id);
        update_passives(&index, &chinese, &inv, &level, &points, &mut status);
        assert_eq!(status.aggregate_modifiers().block_flat, block);
    }
    assert!(inv.set_durability(slot(7), 0));
    update_passives(&index, &chinese, &inv, &level, &points, &mut status);
    assert_eq!(status.aggregate_modifiers().block_flat, 0.);
}

#[test]
#[ignore = "requires the local 1.696 Media pack"]
fn an_attack_passive_counts_its_best_rank_for_its_own_skills() {
    let index = index_skills(packed_test_skills());
    let find = |code: &str| packed_test_skills().iter().find(|s| s.id == code).unwrap();
    // The second family goes on where the first one ends.
    let learned = book(&[
        find("SKILL_EU_WARRIOR_SHIELDP_ATTACK_A_30").ref_id, find("SKILL_EU_WARRIOR_SHIELDP_ATTACK_B_01").ref_id,
    ]);
    let level = Leveled::new(120, 120);
    let points = StatPoints::new(Stats::new_preallocated(140, 140), 0);
    let mut status = ActiveStatusEffects::default();
    let inv = PlayerInventory::for_test(22);
    let (swing, fire) = (find("SKILL_EU_SWORD_BASE_01"), find("SKILL_EU_WIZARD_FIREA_POINT_A_01"));
    let axe = find("SKILL_EU_AXE_BASE_01");
    // These passives name no weapon. The skills that ask for them do.
    update_passives(&index, &learned, &inv, &level, &points, &mut status);
    assert_eq!(attack_bonus(&status, swing, false), 124.);
    assert_eq!((attack_bonus(&status, swing, true), attack_bonus(&status, fire, true)), (0., 0.));
    assert_eq!(attack_bonus(&status, axe, false), 0., "another weapon");
    update_passives(&index, &book(&[]), &inv, &level, &points, &mut status);
    assert_eq!(attack_bonus(&status, swing, false), 0., "unlearned");
}

/// Every name in the lists is set by a passive and asked for by an attack of
/// the same kind. A misspelt or misplaced name would silently do nothing.
#[test]
#[ignore = "requires the local 1.696 Media pack"]
fn packed_attack_values_meet_attacks_of_their_kind() {
    for (names, magical) in [(&PHYSICAL_VALUES[..], false), (&MAGICAL_VALUES[..], true)] {
        for &name in names {
            let sets = packed_test_skills().iter().filter(|s| s.params.iter()
                .any(|p| matches!(p, SkillParam::SetValue { var, .. } if var == name))).count();
            let asks = packed_test_skills().iter().filter(|s| {
                s.params.iter().any(|p| matches!(p, SkillParam::GetValue(var) if var == name))
                    && s.params.iter().any(|p| matches!(p, SkillParam::Attack { kind, .. } if matches!(kind, 8..=10) == magical))
            }).count();
            println!("{name}: set by {sets} ranks, read by {asks} attacks");
            assert!(sets > 0 && asks > 0, "{name}: {sets} {asks}");
        }
    }
}
