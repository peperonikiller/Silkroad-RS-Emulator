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
            sockets: [-1; 3], locked: false,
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
