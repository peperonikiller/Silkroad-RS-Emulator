use super::*;
use silkroad_game_base::ChangeTracked;

fn def(id: u32, code: &str, sub: u8, max: u16) -> RefItemData {
    // Synthetic Media-shaped rows, independent of the installed PK2.
    let mut row = vec!["0".to_owned(); 160];
    row[0] = "1".into();
    row[1] = id.to_string();
    row[2] = code.into();
    row[9] = "3".into();
    row[10] = "3".into();
    row[11] = "11".into();
    row[12] = sub.to_string();
    row[57] = max.to_string();
    row[58] = "2".into();
    row.join("\t").parse().unwrap()
}

fn catalog() -> Catalog {
    let mut defs = Vec::new();
    let mut formula =
        ["EARTH", "WATER", "FIRE", "WIND", "RESULT"].map(|kind| format!("ITEM_ETC_ARCHEMY_ELEMENT_{kind}_01"));
    for (i, name) in formula[..4].iter().enumerate() {
        defs.push(def(1 + i as u32, name, 5, 10));
    }
    formula[4] = "ITEM_ETC_ARCHEMY_MAGICSTONE_STR_01".into();
    let mut tablet = def(5, "TABLET", 3, 20);
    tablet.processing = Some(Box::new(formula.clone()));
    tablet.params = [2, 3, 1, 4];
    let mut stone = def(6, &formula[4], 1, 20);
    stone.params = [1, 0x0A141E00, 0x05230000, 50];
    let mut material = def(7, "BYPRODUCT", 4, 250);
    for (id, code, price) in [(20, "TIER_TWO", 1_400), (21, "TIER_122", 121_095)] {
        let mut priced = def(id, code, 4, 250);
        priced.price = price;
        priced.processing = Some(Box::new(formula.clone()));
        priced.params = [1; 4];
        defs.push(priced);
    }
    material.processing = Some(Box::new(formula));
    material.params = [6, 2, 1, 1];
    defs.extend([tablet, stone, material]);
    defs.push(def(8, "ITEM_ETC_ARCHEMY_RONDO_01", 6, 5000));
    defs.push(def(9, "ITEM_ETC_ARCHEMY_RONDO_02", 6, 5000));
    defs.push(def(10, "ITEM_ETC_ARCHEMY_RONDO_04", 6, 5000));
    defs.push(def(11, "ITEM_MK_HIGH_ACM_PIECE_RARE", 12, 1000));
    defs.push(def(12, "ITEM_MK_HIGH_ACM_RUIN_ELEMENT", 12, 9999));
    defs.push(def(13, "ITEM_ETC_ARCHEMY_ELEMENT_EARTH_02", 5, 10));
    let mut disabled = defs[4].clone();
    disabled.common.ref_id = 18;
    disabled.common.id = "UNAVAILABLE_TABLET".into();
    disabled.processing.as_mut().unwrap()[4] = "ITEM_UNAVAILABLE".into();
    defs.push(disabled);
    for (id, name, class) in [
        (14, "ITEM_CH_SWORD_01_A", 1),
        (15, "ITEM_CH_SWORD_13_B_RARE", 38),
        (16, "ITEM_CH_SWORD_01_A_DEF", 1),
        (17, "ITEM_CH_SWORD_21_A_RARE", 61),
        (83, "ITEM_CH_SWORD_05_A", 13),
    ] {
        let mut weapon = def(id, name, 1, 1);
        weapon.common.type_id = TypeId(3, 1, 6, 2);
        weapon.combat.item_class = class;
        weapon.standard_exchange_flags = id != 16;
        weapon.durability_range = [50, 100];
        weapon.repair_cost = 90;
        if id == 83 {
            weapon.price = 150_000;
        }
        defs.push(weapon);
    }
    for (i, kind) in ["EARTH", "WATER", "FIRE", "WIND"].iter().enumerate() {
        defs.push(def(84 + i as u32, &format!("ITEM_ETC_ARCHEMY_ELEMENT_{kind}_05"), 5, 10));
    }
    let mut attr = def(19, "ITEM_ETC_ARCHEMY_ATTRSTONE_PA_01", 2, 20);
    attr.params = [1, 0x0A141E00, 0x05230000, 50];
    defs.push(attr);
    Box::leak(Box::new(DataMap::new(defs)))
}

fn place(inv: &mut Inventory, data: Catalog, raw: u8, id: u32, amount: u16) {
    let reference = data.find_id(id).unwrap();
    let type_data = if matches!(reference.common.type_id, TypeId(3, 1, _, _)) {
        ItemTypeData::Equipment {
            upgrade_level: 2,
            durability: Some(42),
        }
    } else {
        ItemTypeData::Consumable { amount }
    };
    inv.set_item(
        inv.slot_from_raw(raw).unwrap(),
        Item {
            reference,
            type_data,
            variance: None,
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
        },
    )
    .unwrap();
}

fn count(inv: &Inventory, id: u32) -> u32 {
    inv.items()
        .filter(|(_, i)| i.reference.ref_id() == id)
        .map(|(_, i)| u32::from(i.stack_size()))
        .sum()
}

#[test]
fn tablet_consumes_exact_quantities_by_reference_not_click_order() {
    let data = catalog();
    let mut inv = Inventory::new(23);
    for (slot, id, qty) in [(17, 5, 2), (18, 1, 6), (19, 2, 3), (20, 3, 1), (21, 4, 5)] {
        place(&mut inv, data, slot, id, qty);
    }
    let slots = process_with(&mut inv, &[17, 21, 20, 19, 18], data, &mut rand::rng()).unwrap();
    assert_eq!(slots.len(), 1);
    let stone = inv.get_item_at(inv.slot_from_raw(slots[0]).unwrap()).unwrap();
    assert_eq!(stone.reference.ref_id(), 6);
    assert!(matches!(stone.variance, Some(5 | 10 | 20 | 30 | 35)));
    assert_eq!([1, 2, 3, 4, 5].map(|id| count(&inv, id)), [4, 0, 0, 1, 1]);
}

#[test]
fn generated_attribute_stones_keep_their_own_assimilation_when_stacking() {
    let data = catalog();
    let mut inv = Inventory::new(19);
    place(&mut inv, data, 17, 19, 2);
    let mut stone = output(data, "ITEM_ETC_ARCHEMY_ATTRSTONE_PA_01").unwrap();
    set_assimilation(&mut stone, &mut rand::rng());
    assert!(matches!(stone.variance, Some(5 | 10 | 20 | 30 | 35)));
    let mut outputs = Vec::new();
    deposit(&mut inv, stone, 1, &mut outputs).unwrap();
    assert_eq!(outputs, vec![18]);
    assert_eq!(
        inv.get_item_at(inv.slot_from_raw(18).unwrap()).unwrap().variance,
        stone.variance
    );
    assert_eq!(inv.get_item_at(inv.slot_from_raw(17).unwrap()).unwrap().stack_size(), 2);
}

#[test]
fn missing_result_does_not_charge_a_tablet_or_fall_back_to_a_tradeable_stone() {
    let data = catalog();
    let mut inv = Inventory::new(23);
    for (slot, id, qty) in [(17, 18, 1), (18, 1, 2), (19, 2, 3), (20, 3, 1), (21, 4, 4)] {
        place(&mut inv, data, slot, id, qty);
    }
    assert_eq!(
        process_with(&mut inv, &[17, 18, 19, 20, 21], data, &mut rand::rng()),
        Err(Invalid)
    );
    assert_eq!([1, 2, 3, 4, 6, 18].map(|id| count(&inv, id)), [2, 3, 1, 4, 0, 1]);
    assert!(inv.changes().is_empty());
}

#[test]
fn wrong_degree_duplicate_slot_short_stack_or_equipped_input_leave_everything_alone() {
    let data = catalog();
    let mut inv = Inventory::new(28);
    for (slot, id, qty) in [
        (17, 5, 1),
        (18, 1, 1),
        (19, 2, 3),
        (20, 3, 1),
        (21, 4, 4),
        (22, 13, 3),
        (23, 9, 5),
        (6, 14, 1),
        (24, 16, 1),
        (25, 15, 1),
        (26, 17, 1),
        (27, 10, 10),
    ] {
        place(&mut inv, data, slot, id, qty);
    }
    for slots in [
        &[17, 18, 19, 20, 21][..],
        &[17, 22, 19, 20, 21],
        &[17, 19, 19, 20, 21],
        &[23, 6],
        &[23, 24],
        &[23, 25],
        &[27, 26],
        &[17, 255],
        &[23, 28],
    ] {
        assert_eq!(process_with(&mut inv, slots, data, &mut rand::rng()), Err(Invalid));
        assert!(inv.changes().is_empty());
        assert_eq!(inv.items().count(), 12);
    }
}

#[test]
fn void_rondo_tiers_apply_to_each_unit_before_multiplication() {
    for (price, units, cost) in [(0, 1, 1), (999, 3, 3), (1_000, 3, 6), (1_400, 1, 2), (3_190, 2, 8), (6_600, 1, 7)] {
        assert_eq!(void_rondos(price, units), Ok(cost));
    }
    assert_eq!(void_rondos(u64::MAX, 1), Err(Invalid));
    assert_eq!(void_rondos(1_000_000_000, 5_000), Err(Invalid));
}

#[test]
fn disjoint_charges_the_quote_across_stacks_or_keeps_every_input() {
    let data = catalog();
    let mut inv = Inventory::new(49);
    place(&mut inv, data, 17, 7, 2);
    place(&mut inv, data, 18, 20, 1);
    place(&mut inv, data, 19, 8, 3);
    let mut selected = super::super::inputs(&inv, &[17, 18]).unwrap();
    assert_eq!(automatic_rondo(&mut inv, &mut selected, data), Err(Invalid));
    assert_eq!(process_with(&mut inv, &[17, 18, 19], data, &mut rand::rng()), Err(Invalid));
    assert!(inv.changes().is_empty());
    assert_eq!([7, 20, 8].map(|id| count(&inv, id)), [2, 1, 3]);

    place(&mut inv, data, 25, 8, 2);
    let mut selected = super::super::inputs(&inv, &[17, 18]).unwrap();
    automatic_rondo(&mut inv, &mut selected, data).unwrap();
    assert_eq!([1, 2, 3, 4, 7, 20, 8].map(|id| count(&inv, id)), [13, 5, 3, 3, 0, 0, 1]);
}

#[test]
fn automatic_rondo_totals_can_exceed_a_single_u16() {
    let data = catalog();
    // Three stacks of 180 at 122 Rondos per unit cost 65,880.
    let mut inv = Inventory::new(240);
    for raw in 17..20 {
        place(&mut inv, data, raw, 21, 180);
    }
    for raw in 20..34 {
        place(&mut inv, data, raw, 8, 5_000);
    }
    let mut selected = super::super::inputs(&inv, &[17, 18, 19]).unwrap();
    automatic_rondo(&mut inv, &mut selected, data).unwrap();
    assert_eq!([1, 2, 3, 4, 8, 21].map(|id| count(&inv, id)), [540, 540, 540, 540, 4_120, 0]);
}

#[test]
fn void_rondo_dissolves_whole_stacks_and_reports_merge_and_spill() {
    let data = catalog();
    let mut inv = Inventory::new(26);
    place(&mut inv, data, 17, 8, 2);
    place(&mut inv, data, 18, 7, 2);
    place(&mut inv, data, 19, 7, 1);
    place(&mut inv, data, 20, 1, 9);
    assert_eq!(
        process_with(&mut inv, &[17, 18, 19], data, &mut rand::rng()),
        Err(Invalid)
    );
    assert!(inv.changes().is_empty());
    place(&mut inv, data, 17, 8, 4);
    let slots = process_with(&mut inv, &[17, 18, 19], data, &mut rand::rng()).unwrap();
    assert!(slots.contains(&20));
    assert_eq!(slots.len(), 6);
    assert_eq!([1, 2, 3, 4, 7, 8].map(|id| count(&inv, id)), [27, 6, 3, 3, 0, 1]);
    assert!(inv
        .items()
        .all(|(_, item)| item.stack_size() <= item.reference.max_stack_size));
    assert_eq!(
        process_with(&mut inv, &[17, 18, 19], data, &mut rand::rng()),
        Err(Invalid)
    );
}

#[test]
fn no_credit_or_debit_if_outputs_cannot_fit() {
    let data = catalog();
    let mut inv = Inventory::new(19);
    place(&mut inv, data, 17, 9, 2);
    place(&mut inv, data, 18, 14, 1);
    assert_eq!(process_with(&mut inv, &[17, 18], data, &mut rand::rng()), Err(Full));
    assert_eq!(count(&inv, 9), 2);
    assert_eq!(count(&inv, 14), 1);
    assert!(inv.changes().is_empty());
}

#[test]
fn destroyer_selects_classic_and_advanced_outputs_by_grade() {
    let data = catalog();
    let mut inv = Inventory::new(35);
    place(&mut inv, data, 17, 9, 2);
    place(&mut inv, data, 18, 14, 1);
    process_with(&mut inv, &[17, 18], data, &mut rand::rng()).unwrap();
    assert_eq!([1, 2, 3, 4, 9, 14].map(|id| count(&inv, id)), [1, 1, 1, 1, 1, 0]);
    place(&mut inv, data, 30, 10, 2);
    place(&mut inv, data, 31, 15, 1);
    assert_eq!(process_with(&mut inv, &[30, 31], data, &mut rand::rng()), Err(Invalid));
    place(&mut inv, data, 30, 10, 4);
    process_with(&mut inv, &[30, 31], data, &mut rand::rng()).unwrap();
    assert_eq!([10, 11, 12, 15].map(|id| count(&inv, id)), [1, 1, 3, 0]);
}

#[test]
fn official_disjoint_charges_only_void_rondos_across_bag_stacks() {
    let data = catalog();
    let mut inv = Inventory::new(59);
    place(&mut inv, data, 17, 9, 4);
    place(&mut inv, data, 18, 8, 1);
    place(&mut inv, data, 51, 8, 3);
    place(&mut inv, data, 53, 7, 2);
    let mut selected = super::super::inputs(&inv, &[53]).unwrap();
    let out = automatic_rondo(&mut inv, &mut selected, data).unwrap();
    assert_eq!(out.len(), 5);
    assert_eq!(selected.iter().map(|(slot, _)| u8::from(*slot)).collect::<Vec<_>>(), [53, 18, 51]);
    assert_eq!([1, 2, 3, 4, 7, 8, 9].map(|id| count(&inv, id)), [12, 4, 2, 2, 0, 2, 4]);
}

#[test]
fn disjoint_keeps_selected_cells_clear_when_elements_can_go_elsewhere() {
    let data = catalog();
    let mut inv = Inventory::new(26);
    for (raw, id, amount) in [(17, 7, 1), (18, 7, 1), (19, 8, 1), (25, 8, 2)] {
        place(&mut inv, data, raw, id, amount);
    }
    let mut selected = super::super::inputs(&inv, &[17, 18]).unwrap();
    let out = automatic_rondo(&mut inv, &mut selected, data).unwrap();
    // Earth spills into a second stack. The spent Rondo cell can be reused.
    assert_eq!(out, [19, 20, 21, 22, 23]);
    for raw in [17, 18] {
        assert!(inv.get_item_at(inv.slot_from_raw(raw).unwrap()).is_none());
    }
    assert_eq!([1, 2, 3, 4, 7, 8].map(|id| count(&inv, id)), [12, 4, 2, 2, 0, 1]);
}

#[test]
fn disjoint_can_still_use_the_last_two_cells_freed_by_materials() {
    let data = catalog();
    let mut inv = Inventory::new(22);
    place(&mut inv, data, 17, 7, 1);
    place(&mut inv, data, 18, 7, 1);
    place(&mut inv, data, 19, 8, 2);
    let mut selected = super::super::inputs(&inv, &[17, 18]).unwrap();
    let out = automatic_rondo(&mut inv, &mut selected, data).unwrap();
    assert_eq!(out, [19, 20, 21, 17, 18]);
    assert_eq!([1, 2, 3, 4, 7, 8].map(|id| count(&inv, id)), [12, 4, 2, 2, 0, 0]);
}

#[test]
fn official_dismantle_consumes_one_destroyer_and_only_the_selected_sword() {
    let data = catalog();
    let mut inv = Inventory::new(59);
    place(&mut inv, data, 49, 9, 1);
    place(&mut inv, data, 50, 14, 1);
    place(&mut inv, data, 51, 8, 2);
    place(&mut inv, data, 52, 14, 1);
    let mut selected = super::super::inputs(&inv, &[50]).unwrap();
    automatic_rondo(&mut inv, &mut selected, data).unwrap();
    assert_eq!([1, 2, 3, 4, 8, 9, 14].map(|id| count(&inv, id)), [1, 1, 1, 1, 2, 0, 1]);
    assert!(super::super::inputs(&inv, &[50]).is_err());
}

#[test]
fn classic_destroyer_quotes_follow_base_price() {
    for (price, cost) in [
        (15_250, 1),
        (19_999, 1),
        (20_000, 2),
        (38_750, 2),
        (150_000, 8),
        (500_000, 26),
        (1_724_000, 87),
        (5_614_000, 281),
        (8_268_000, 414),
        (9_142_000, 458),
    ] {
        assert_eq!(destroyer_rondos(price), Ok(cost));
    }
    assert_eq!(destroyer_rondos(u64::MAX), Err(Invalid));
}

#[test]
fn classic_dismantle_debits_the_full_quote_and_preserves_degree_yields() {
    let data = catalog();
    let mut inv = Inventory::new(49);
    place(&mut inv, data, 17, 9, 7);
    place(&mut inv, data, 18, 83, 1);
    let mut selected = super::super::inputs(&inv, &[18]).unwrap();
    assert_eq!(automatic_rondo(&mut inv, &mut selected, data), Err(Invalid));
    assert_eq!(process_with(&mut inv, &[17, 18], data, &mut rand::rng()), Err(Invalid));
    assert!(inv.changes().is_empty());
    assert_eq!([9, 83].map(|id| count(&inv, id)), [7, 1]);

    place(&mut inv, data, 25, 9, 2);
    let mut selected = super::super::inputs(&inv, &[18]).unwrap();
    automatic_rondo(&mut inv, &mut selected, data).unwrap();
    assert_eq!([9, 83].map(|id| count(&inv, id)), [1, 0]);
    assert_eq!([84, 85, 86, 87].map(|id| count(&inv, id)), [5; 4]);
}

#[test]
fn automatic_rondo_rejects_missing_supplies_and_full_bags_without_charges() {
    let data = catalog();
    let mut inv = Inventory::new(20);
    place(&mut inv, data, 17, 7, 2);
    place(&mut inv, data, 18, 8, 1);
    place(&mut inv, data, 19, 14, 1);
    for raw in [17, 19] {
        let mut selected = super::super::inputs(&inv, &[raw]).unwrap();
        assert_eq!(automatic_rondo(&mut inv, &mut selected, data), Err(Invalid));
        assert!(inv.changes().is_empty());
    }
    assert!(super::super::inputs(&inv, &[17, 17]).is_err());
    place(&mut inv, data, 18, 8, 2);
    let mut selected = super::super::inputs(&inv, &[17]).unwrap();
    assert_eq!(automatic_rondo(&mut inv, &mut selected, data), Err(Full));
    assert!(inv.changes().is_empty());
    assert_eq!([7, 8, 14].map(|id| count(&inv, id)), [2, 2, 1]);
}
