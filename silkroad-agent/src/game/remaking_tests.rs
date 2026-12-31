use super::*;
use silkroad_game_base::{ChangeTracked, InventoryChange, ItemTypeData, Stats};

fn consumable(reference: &'static RefItemData) -> Item {
    Item {
        magic: [0; 11], advanced: 0, sockets: [-1; 3], reference, variance: None,
        type_data: ItemTypeData::Consumable { amount: 1 },
    }
}

fn armor(reference: &'static RefItemData) -> Item {
    Item {
        variance: Some(77), advanced: 2,
        type_data: ItemTypeData::Equipment { upgrade_level: 5, durability: Some(31) },
        ..consumable(reference)
    }
}

fn using(slot: u8, item: &RefItemData, extra: Vec<u8>) -> ItemUseRequest {
    ItemUseRequest { slot, type_id: item.common.type_id.to_packed_le_bytes(), extra }
}

#[test]
fn a_reset_returns_the_spent_points_and_keeps_those_of_the_levels() {
    let mut points = StatPoints::new(Stats::new(69 + 30, 69 + 12), 4);
    let Some(Progress::Stats { strength, intelligence, left }) = spent_points(&points, 50) else { panic!() };
    assert_eq!((strength, intelligence), (30, 12));
    assert_eq!((left.strength, left.intelligence, left.points), (69, 69, 46));
    // A level that comes before the commit stays.
    points.apply_level_up();
    points.take_back(strength, intelligence);
    assert_eq!((points.stats().strength(), points.stats().intelligence(), points.remaining_points()), (70, 70, 49));
    assert!(spent_points(&points, 51).is_none());
    assert!(spent_points(&StatPoints::new(Stats::new(20, 20), 0), 1).is_none());
}

#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2"]
fn packed_stat_scroll_needs_a_level_of_its_range_and_something_to_undo() {
    let items = crate::world::packed_test_items();
    let scroll = items.find_id(24637).unwrap();
    let mut bag = PlayerInventory::for_test(49);
    let slot = bag.slot_from_raw(17).unwrap();
    bag.set_item(slot, consumable(scroll)).unwrap();
    let spent = StatPoints::new(Stats::new(200, 69), 0);
    let ask = |request: ItemUseRequest, level, points: &StatPoints| plan(items, &bag, GoldPouch::new(5), &request, level, points);
    for level in [40, 51] {
        assert_eq!(ask(using(17, scroll, vec![]), level, &spent).err(), Some(LEVEL_MISMATCH));
    }
    assert_eq!(ask(using(17, scroll, vec![]), 50, &StatPoints::new(Stats::new(69, 69), 9)).err(), Some(INVALID_ITEM));
    assert_eq!(ask(using(17, scroll, vec![18]), 50, &spent).err(), Some(INVALID_ITEM));
    assert_eq!(ask(using(18, scroll, vec![]), 50, &spent).err(), Some(INVALID_ITEM));
    let (draft, receipt) = ask(using(17, scroll, vec![]), 50, &spent).ok().unwrap();
    assert!(draft.inventory.get_item_at(slot).is_none());
    assert!(matches!(draft.progress, Some(Progress::Stats { strength: 131, intelligence: 0, .. })));
    assert!(matches!(receipt, Receipt::Spirit(ItemUseResponse::Success { slot: 17, remaining_amount: 0, .. })));
    // The skill scroll of the same type asks with 74F8.
    assert!(!handles(items.find_id(40557).unwrap()));
}

#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2"]
fn packed_gender_scroll_keeps_everything_but_the_gender() {
    let items = crate::world::packed_test_items();
    let points = StatPoints::new(Stats::default(), 0);
    let scroll = items.find_id(9229).unwrap();
    let male = |degree: u8| items.iter().find(|r| {
        r.common.service && r.biological_type == RefBiologicalType::Male
            && matches!(r.common.type_id, TypeId(3, 1, 1, _)) && r.combat.degree() == degree
    }).unwrap();
    let mut bag = PlayerInventory::for_test(49);
    let place = |raw| PlayerInventory::for_test(49).slot_from_raw(raw).unwrap();
    bag.set_item(place(17), consumable(scroll)).unwrap();
    bag.set_item(place(18), armor(male(9))).unwrap();
    bag.set_item(place(19), armor(male(10))).unwrap();
    bag.set_item(place(1), armor(male(9))).unwrap();
    let ask = |extra| plan(items, &bag, GoldPouch::new(5), &using(17, scroll, extra), 100, &points);
    for (extra, error) in [
        (vec![], INVALID_ITEM), (vec![18, 0], INVALID_ITEM), (vec![1], WORN), (vec![19], DEGREE_TOO_HIGH),
        (vec![17], WRONG_TARGET), (vec![30], WRONG_TARGET),
    ] {
        assert_eq!(ask(extra).err(), Some(error));
    }
    let (mut draft, receipt) = ask(vec![18]).ok().unwrap();
    // What is not among the changes never reaches the database.
    let changed = draft.inventory.changes();
    assert!(changed.iter().any(|change| matches!(change, InventoryChange::AddItem { slot, item }
        if slot.as_raw() == 18 && item.reference.biological_type == RefBiologicalType::Female)));
    assert!(changed.iter().any(|change| matches!(change, InventoryChange::RemoveItem { slot } if slot.as_raw() == 17)));
    let made = draft.inventory.get_item_at(place(18)).unwrap();
    assert_eq!(made.reference.biological_type, RefBiologicalType::Female);
    assert_eq!((made.variance, made.advanced), (Some(77), 2));
    assert!(matches!(made.type_data, ItemTypeData::Equipment { upgrade_level: 5, durability: Some(31) }));
    assert!(draft.inventory.get_item_at(place(17)).is_none());
    assert!(matches!(receipt, Receipt::SpiritBoost(_, update) if update == BagItemUpdate::item(18, made.reference.common.ref_id)));
}

/// Both ways lead back to the same piece, and no piece turns into another kind.
#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2"]
fn packed_armor_through_degree_nine_has_a_version_for_the_other_gender() {
    let items = crate::world::packed_test_items();
    let mut without = Vec::new();
    let mut count = 0;
    for piece in items.iter().filter(|r| {
        r.common.service && matches!(r.common.type_id, TypeId(3, 1, 1..=3 | 9..=11, _))
            && matches!(r.biological_type, RefBiologicalType::Male | RefBiologicalType::Female) && r.combat.degree() <= 9
    }) {
        match other_gender(items, &armor(piece), 9) {
            Ok(other) => {
                assert_eq!(other.required_level, piece.required_level, "{}", piece.code());
                assert_eq!(other_gender(items, &armor(other), 9).unwrap().common.ref_id, piece.common.ref_id);
                count += 1;
            },
            Err(_) => without.push(piece.code()),
        }
    }
    assert!(count > 5000 && without.is_empty(), "{count} {without:?}");
}
