use super::*;
use crate::game::alchemy::stones::load_test_catalog;
use silkroad_game_base::ChangeTracked;
use silkroad_protocol::inventory::InventoryOperationResponseData as Reply;

fn items() -> &'static DataMap<RefItemData> {
    load_test_catalog();
    crate::world::packed_test_items()
}

fn piece(code: &str) -> Item {
    let mut item = output(items(), code).unwrap();
    item.type_data = ItemTypeData::Equipment { upgrade_level: 0, durability: None };
    item.variance = Some(0x1234_5678);
    item
}

fn draft(item: Item, gold: u64) -> Draft {
    let mut bag = PlayerInventory::for_test(40);
    let slot = bag.slot_from_raw(17).unwrap();
    bag.set_item(slot, item).unwrap();
    bag.changes();
    Draft::new(&bag, GoldPouch::new(gold))
}

fn held(draft: &Draft) -> Item {
    *draft.inventory.get_item_at(draft.inventory.slot_from_raw(17).unwrap()).unwrap()
}

fn ask(draft: &mut Draft, wanted: &str) -> Result<EquipmentExchangeReply, u16> {
    let wanted = items().find_code(wanted).unwrap().common.ref_id;
    convert(draft, &EquipmentExchangeRequest { npc: 1, slot: 17, wanted }, items()).map_err(code)
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn exchange_does_not_repair_a_broken_weapon() {
    for (from, to) in [("ITEM_CH_SWORD_05_B", "ITEM_CH_BOW_05_B"), ("ITEM_CH_BOW_05_B", "ITEM_CH_SWORD_05_B")] {
        let mut broken = piece(from);
        broken.type_data = ItemTypeData::Equipment { upgrade_level: 0, durability: Some(0) };
        let mut bag = draft(broken, 100_000);
        assert!(ask(&mut bag, to).is_ok());
        assert_eq!(held(&bag).durability(), 0);
    }
}

#[test]
fn words_that_can_replace_one_another() {
    assert_eq!(kind("ITEM_CH_SWORD_05_B_RARE"), Some((0, "CH_SWORD", "05_B_RARE")));
    assert_eq!(kind("ITEM_EU_TSTAFF_05_B"), Some((1, "EU_TSTAFF", "05_B")));
    assert_eq!(kind("ITEM_CH_M_HEAVY_03_BA_A"), Some((3, "CH_M_HEAVY", "03_BA_A")));
    for code in ["ITEM_CH_SHIELD_05_B", "ITEM_CH_RING_05_B", "ITEM_ETC_CHARGE_GOLD", "ITEM_CH_SWORDS_05_B"] {
        assert_eq!(kind(code), None, "{code}");
    }
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn the_new_weapon_keeps_what_was_on_the_old_one() {
    let mut sword = piece("ITEM_CH_SWORD_05_B");
    // Strength, intelligence and an open socket.
    let options = crate::game::alchemy::stones::pop_options(5, 3).unwrap();
    sword.set_magic(&options);
    sword.sockets = [0, (40_000_i64 << 32) | 7, -1];
    let max = sword.max_durability();
    sword.type_data = ItemTypeData::Equipment { upgrade_level: 0, durability: Some(max - 5) };
    let mut draft = draft(sword, 100_000);
    assert_eq!(ask(&mut draft, "ITEM_CH_BOW_05_B"), Ok(EquipmentExchangeReply::Success { slot: 17 }));
    let bow = held(&draft);
    assert_eq!(bow.reference.code(), "ITEM_CH_BOW_05_B");
    assert_eq!((bow.magic_options(), bow.sockets, bow.variance), (&options[..], sword.sockets, sword.variance));
    assert_eq!(bow.durability(), bow.max_durability() - 5);
    // 15 percent of 200500, the price of the sword and not of the bow.
    assert_eq!(draft.gold.amount(), 100_000 - 30_075);
    assert!(matches!(draft.debits[..], [
        InventoryOperationResult::Success(Reply::RemovedByServer { slot: 17, .. }),
        InventoryOperationResult::Success(Reply::PickupItem(_)),
    ]));
    // The change of the bag is what the checkout saves.
    let bag = &mut draft.inventory;
    assert_eq!(bag.changes().len(), 2);
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn only_plain_pieces_of_the_same_series_are_taken() {
    let sword = piece("ITEM_CH_SWORD_05_B");
    let mut refused = |item: Item, gold, wanted: &str, error| {
        let mut draft = draft(item, gold);
        assert_eq!(ask(&mut draft, wanted), Err(code(error)), "{wanted}");
        assert!(held(&draft).reference.code() == item.reference.code() && draft.gold.amount() == gold);
        assert!(draft.debits.is_empty() && draft.inventory.changes().is_empty());
    };
    for wanted in ["ITEM_CH_SWORD_05_B", "ITEM_CH_BOW_05_C", "ITEM_CH_BOW_06_B", "ITEM_EU_DAGGER_05_B", "ITEM_CH_M_HEAVY_05_BA_B"] {
        refused(sword, 100_000, wanted, Error::Unusable);
    }
    refused(sword, 30_074, "ITEM_CH_BOW_05_B", Error::NotEnoughGold);
    let plus = Item { type_data: ItemTypeData::Equipment { upgrade_level: 1, durability: None }, ..sword };
    refused(plus, 100_000, "ITEM_CH_BOW_05_B", Error::Unusable);
    refused(Item { advanced: 1, ..sword }, 100_000, "ITEM_CH_BOW_05_B", Error::Unusable);
    // Sex and part stay.
    let armour = piece("ITEM_CH_M_HEAVY_05_BA_B");
    refused(armour, 1_000_000, "ITEM_CH_W_LIGHT_05_BA_B", Error::Unusable);
    refused(armour, 1_000_000, "ITEM_CH_M_LIGHT_05_LA_B", Error::Unusable);
    let mut worn = draft(armour, 1_000_000);
    assert!(ask(&mut worn, "ITEM_CH_M_LIGHT_05_BA_B").is_ok());
}

/// Every pair that the client can offer keeps its options and sockets.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn pairs_of_the_client_data() {
    let mut pairs = 0;
    let codes: std::collections::HashMap<_, _> = items().iter().map(|item| (item.code(), item)).collect();
    for old in items().iter().filter(|item| item.common.service) {
        let Some((row, word, rest)) = kind(old.code()) else { continue };
        for other in KINDS[row].iter().filter(|other| **other != word) {
            let Some(new) = codes.get(format!("ITEM_{other}_{rest}").as_str()) else { continue };
            let (a, b) = (&old.combat, &new.combat);
            assert_eq!((a.degree(), a.max_sockets, a.max_magic_options), (b.degree(), b.max_sockets, b.max_magic_options));
            pairs += 1;
        }
    }
    println!("{pairs} pairs");
    assert!(pairs > 20_000);
}

/// Nobody can turn their gear into gear of the other race or gender, whatever they ask for.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn no_exchange_leads_to_the_other_race() {
    let all = items();
    let codes: std::collections::HashMap<_, _> = all.iter().map(|item| (item.code(), item)).collect();
    let (mut taken, mut refused) = (0, 0);
    for old in all.iter().filter(|item| item.common.service && item.can_trade) {
        let Some((row, word, rest)) = kind(old.code()) else { continue };
        if old.combat.degree() > HIGHEST_DEGREE {
            continue;
        }
        for (other_row, words) in KINDS.iter().enumerate() {
            for other in words.iter().filter(|other| **other != word) {
                let Some(new) = codes.get(format!("ITEM_{other}_{rest}").as_str()).filter(|new| new.common.service) else { continue };
                let item = Item {
                    reference: old, magic: [0; 11], advanced: 0, sockets: [-1; 3], variance: Some(0),
                    type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
                };
                let mut bag = draft(item, u64::MAX / 4);
                let request = EquipmentExchangeRequest { npc: 1, slot: 17, wanted: new.common.ref_id };
                let result = convert(&mut bag, &request, all).map_err(code);
                if other_row == row {
                    assert!(result.is_ok(), "{} to {}", old.code(), new.code());
                    let held = held(&bag).reference;
                    assert!(held.common.country == old.common.country, "{} to {}", old.code(), new.code());
                    assert_eq!(held.biological_type, old.biological_type, "{} to {}", old.code(), new.code());
                    taken += 1;
                } else {
                    assert_eq!(result, Err(code(Error::Unusable)), "{} to {}", old.code(), new.code());
                    refused += 1;
                }
            }
        }
    }
    println!("{taken} exchanges, {refused} refused");
    assert!(taken > 10_000 && refused > 10_000);
}
