use super::*;
use crate::comp::inventory::PlayerInventory;
use silkroad_data::itemdata::RefItemData;
use silkroad_game_base::{ChangeTracked, ItemTypeData, Race};
use Error::{DifferentRegion, DifferentSex, EquipItemErr, InvalidTarget, InventoryFull, TooLowLevel};

struct Piece {
    id: u32,
    kind: (u8, u8),
    country: u8,
    sex: u8,
    level: u8,
    attachable: bool,
}

/// Ordinary male clothes. Kinds: 1 hat, 2 dress, 3 attachment, 4 others.
fn piece(id: u32, part: u8) -> Piece {
    Piece { id, kind: (13, part), country: 3, sex: 1, level: 0, attachable: part == 2 }
}

impl From<Piece> for Item {
    fn from(piece: Piece) -> Self {
        let mut columns = vec!["0".to_owned(); 160];
        for (column, value) in [
            (0, 1),
            (1, piece.id),
            (9, 3),
            (10, 1),
            (11, piece.kind.0.into()),
            (12, piece.kind.1.into()),
            (14, piece.country.into()),
            (32, 1),
            (33, piece.level.into()),
            (57, 1),
            (58, piece.sex.into()),
            (159, piece.attachable.into()),
        ] {
            columns[column] = value.to_string();
        }
        columns[2] = format!("TEST_{}", piece.id);
        let reference: RefItemData = columns.join("\t").parse().unwrap();
        Item {
            reference: Box::leak(Box::new(reference)),
            type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            variance: None,
        }
    }
}

fn man() -> Wearer<'static> {
    Wearer::from_model(20, Race::Chinese, "CHAR_CH_MAN_TEST", None)
}

fn bag(size: usize, items: Vec<(u8, Piece)>) -> PlayerInventory {
    let mut inventory = PlayerInventory::for_test(size);
    for (raw, piece) in items {
        let slot = MainInventorySlot::from_raw(raw).unwrap();
        inventory.set_item(slot, piece.into()).unwrap();
    }
    inventory
}

/// Raw slot and item id of everything the character has.
fn content(inventory: &Inventory) -> Vec<(u8, u32)> {
    let mut all: Vec<_> =
        inventory.items().map(|(slot, item)| (slot.as_raw(), item.reference.common.ref_id)).collect();
    all.sort();
    all
}

/// Runs a request like the game does: a refusal throws the draft away.
fn act(live: &mut PlayerInventory, who: Wearer, bag: u8, avatar: u8, equip: bool) -> Result<Reply, Error> {
    let mut draft = live.preview();
    let reply = change(&mut draft, who, bag, avatar, equip)?;
    assert!(!draft.changes().is_empty(), "an accepted request must be saved");
    live.apply_quest_inventory(draft);
    Ok(reply)
}

fn dress(live: &mut PlayerInventory, bag: u8, avatar: u8) -> Result<Reply, Error> {
    act(live, man(), bag, avatar, true)
}

fn undress(live: &mut PlayerInventory, avatar: u8, bag: u8) -> Result<Reply, Error> {
    act(live, man(), bag, avatar, false)
}

#[test]
fn every_kind_goes_to_its_own_cell_whatever_empty_cell_the_client_names() {
    let worn = [(13, 1), (14, 2), (15, 3), (253, 4)];
    for asked in 0..4 {
        let mut live = bag(30, (1..=4).map(|part| (16 + part, piece(part.into(), part))).collect());
        for part in [2, 1, 3, 4] {
            let reply = dress(&mut live, 16 + part, asked).unwrap();
            assert!(matches!(reply, Reply::EquipAvatar { bag, avatar, amount: 1, additional }
                if bag == 16 + part && avatar == part - 1 && additional.is_empty()));
        }
        assert_eq!(content(&live), worn);
        assert_eq!(visible(&live).iter().map(|item| item.item_id).collect::<Vec<_>>(), [1, 2, 3, 4]);
        // Clothes other than the dress leave alone.
        for (avatar, to) in [(0, 20), (2, 21), (3, 22), (1, 23)] {
            assert!(matches!(undress(&mut live, avatar, to).unwrap(), Reply::UnequipAvatar { additional, .. }
                if additional.is_empty()));
        }
        assert_eq!(content(&live), [(20, 1), (21, 3), (22, 4), (23, 2)]);
        assert!(visible(&live).is_empty());
    }
}

#[test]
fn clothes_for_somebody_else_are_refused() {
    let hat = || piece(1, 1);
    let woman = Wearer::from_model(20, Race::Chinese, "CHAR_CH_WOMAN_TEST", None);
    let european = Wearer::from_model(20, Race::European, "CHAR_EU_MAN_TEST", None);
    let of = |country| Piece { country, ..hat() };
    for (item, who, answer) in [
        (hat(), woman, Some(DifferentSex)),
        (Piece { sex: 0, ..hat() }, man(), Some(DifferentSex)),
        (Piece { sex: 0, ..hat() }, woman, None),
        (Piece { sex: 2, ..hat() }, woman, None),
        (of(0), european, Some(DifferentRegion)),
        (of(1), man(), Some(DifferentRegion)),
        (of(0), man(), None),
        (of(1), european, None),
        (Piece { level: 21, ..hat() }, man(), Some(TooLowLevel)),
        (Piece { level: 20, ..hat() }, man(), None),
    ] {
        let mut live = bag(20, vec![(17, item)]);
        let refused = act(&mut live, who, 17, 0, true).err();
        assert_eq!(format!("{refused:?}"), format!("{answer:?}"));
        let place = if answer.is_some() { 17 } else { 13 };
        assert_eq!(content(&live), [(place, 1)]);
    }
}

#[test]
fn malformed_requests_change_nothing() {
    let sword = Piece { kind: (6, 2), ..piece(6, 1) };
    let mut live = bag(20, vec![(13, piece(1, 1)), (17, piece(2, 2)), (18, sword)]);
    let before = content(&live);
    // Cell 4 holds only the spirit, there is no cell 5, 18 is no clothing and
    // 13, 19, 20, 253 and 255 are empty or no bag cells.
    for (raw, avatar, error) in [
        (17, 4, EquipItemErr),
        (17, 5, EquipItemErr),
        (17, 255, EquipItemErr),
        (18, 0, EquipItemErr),
        (19, 0, InvalidTarget),
        (20, 0, InvalidTarget),
        (13, 0, InvalidTarget),
        (253, 3, InvalidTarget),
        (255, 0, InvalidTarget),
    ] {
        let refused = dress(&mut live, raw, avatar).unwrap_err();
        assert_eq!(format!("{refused:?}"), format!("{error:?}"), "{raw} {avatar}");
    }
    for (avatar, raw, error) in [
        (0, 17, EquipItemErr),
        (0, 18, EquipItemErr),
        (0, 20, InvalidTarget),
        (0, 13, InvalidTarget),
        (0, 253, InvalidTarget),
        (1, 19, InvalidTarget),
        (4, 19, InvalidTarget),
        (5, 19, InvalidTarget),
    ] {
        let refused = undress(&mut live, avatar, raw).unwrap_err();
        assert_eq!(format!("{refused:?}"), format!("{error:?}"), "{avatar} {raw}");
    }
    // The ordinary move cannot reach the avatar window either.
    for (from, to) in [(17, 14), (17, 13), (13, 19), (17, 253), (13, 16)] {
        let slot = |raw| MainInventorySlot::from_raw(raw).unwrap();
        let mut draft = live.preview();
        assert!(super::super::equipment::plan_move(&mut draft, man(), slot(from), slot(to), 1).is_err());
        assert!(draft.changes().is_empty());
    }
    assert_eq!(content(&live), before);
}

#[test]
fn a_piece_swaps_directly_with_one_of_its_kind() {
    let mut live = bag(20, vec![(13, piece(1, 1)), (17, piece(5, 1)), (18, piece(3, 4))]);
    dress(&mut live, 17, 0).unwrap();
    assert_eq!(content(&live), [(13, 5), (17, 1), (18, 3)]);
    // Dragging the worn hat onto another one works the same way.
    undress(&mut live, 0, 17).unwrap();
    assert_eq!(content(&live), [(13, 1), (17, 5), (18, 3)]);
    assert!(undress(&mut live, 0, 18).is_err());
    // It must also suit the wearer.
    let mut live = bag(20, vec![(13, piece(1, 1)), (17, Piece { sex: 0, ..piece(5, 1) })]);
    assert!(matches!(undress(&mut live, 0, 17), Err(DifferentSex)));
    assert_eq!(content(&live), [(13, 1), (17, 5)]);
}

#[test]
fn an_attachment_needs_a_dress_that_holds_it() {
    let closed = || Piece { attachable: false, ..piece(20, 2) };
    let mut live = bag(20, vec![(17, piece(3, 3)), (18, closed()), (19, piece(2, 2))]);
    assert!(matches!(dress(&mut live, 17, 0), Err(EquipItemErr)));
    dress(&mut live, 18, 1).unwrap();
    assert!(matches!(dress(&mut live, 17, 0), Err(EquipItemErr)));
    dress(&mut live, 19, 1).unwrap();
    dress(&mut live, 17, 2).unwrap();
    // The closed dress is now in 19 and would leave the attachment without a place.
    assert!(matches!(dress(&mut live, 19, 1), Err(EquipItemErr)));
    assert_eq!(content(&live), [(14, 2), (15, 3), (19, 20)]);
    // Taking the dress off can say so in its reply.
    let reply = undress(&mut live, 1, 19).unwrap();
    assert!(matches!(reply, Reply::UnequipAvatar { avatar: 1, bag: 19, amount: 1, additional }
        if additional == [AdditionalMove::UnequipAvatar { avatar: 2, bag: 17, amount: 1 }]));
    assert_eq!(content(&live), [(14, 20), (17, 3), (19, 2)]);
}

#[test]
fn a_dress_takes_its_attachment_along_or_stays() {
    let worn = || vec![(13, piece(1, 1)), (14, piece(2, 2)), (15, piece(3, 3)), (253, piece(4, 4))];
    let mut live = bag(18, worn());
    let before = content(&live);
    assert!(matches!(undress(&mut live, 1, 17), Err(InventoryFull)), "one free cell is not enough");
    assert_eq!(content(&live), before);
    let mut live = bag(19, worn());
    let reply = undress(&mut live, 1, 17).unwrap();
    assert!(matches!(reply, Reply::UnequipAvatar { avatar: 1, bag: 17, amount: 1, additional }
        if additional == [AdditionalMove::UnequipAvatar { avatar: 2, bag: 18, amount: 1 }]));
    assert_eq!(content(&live), [(13, 1), (17, 2), (18, 3), (253, 4)]);
}

/// Drops, sales, trades, stalls, chests and pets take only `Bag` slots.
#[test]
fn worn_clothes_are_no_bag_items_and_the_bag_never_grows_into_them() {
    for raw in [13, 14, 15, 16, 253] {
        let slot = MainInventorySlot::from_raw(raw).unwrap();
        assert!(matches!(slot, MainInventorySlot::Equipment(_)) && cell(slot).is_some());
        assert_eq!(slot.as_raw(), raw);
    }
    for raw in (0..13).chain(17..=252) {
        assert!(cell(MainInventorySlot::from_raw(raw).unwrap()).is_none());
    }
    assert!(MainInventorySlot::from_raw(254).is_err() && MainInventorySlot::from_raw(255).is_err());
    let mut full = Inventory::new(253);
    assert!(full.expand_bag(1).is_none());
    let item: Item = piece(9, 1).into();
    for raw in 17..=252 {
        full.set_item(MainInventorySlot::from_raw(raw).unwrap(), item).unwrap();
    }
    assert!(full.empty_slot().is_none());
}

#[test]
#[ignore = "requires local 1.696 Media.pk2"]
fn real_clothes_and_options_count_only_while_worn() {
    use crate::comp::player::StatPoints;
    use crate::game::combat_stats::{compute_player_combat_stats, equipment_bonuses};
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(),
        crate::world::BLOWFISH_KEY,
    )
    .unwrap();
    crate::world::WorldData::load_data_from(&media).unwrap();
    let real = |id: u32, magic: &[u64]| {
        let mut item = Item { reference: crate::world::WorldData::items().find_id(id).unwrap(), ..piece(id, 1).into() };
        item.set_magic(magic);
        item
    };
    let option = |id: u64, value: u64| value << 32 | id;
    let mut live = PlayerInventory::for_test(40);
    for (raw, item) in [
        // Hat: STR, ER, MP, absorption, MP recovery. Dress: STR 2 and 3, HP, damage, monster
        // defence, HP recovery. Attachment: HR, HP recovery.
        (17, real(23289, &[option(246, 1), option(249, 5), option(251, 150), option(253, 5), option(256, 25)])),
        (18, real(23293, &[option(364, 1), option(365, 1), option(250, 150), option(252, 5), option(254, 1), option(370, 1), option(255, 25)])),
        (19, real(24154, &[option(248, 5), option(255, 25)])),
        (20, real(10144, &[option(232, 9), option(233, 2)])),
        (21, real(23297, &[])),
        (22, real(23290, &[])),
    ] {
        live.set_item(MainInventorySlot::from_raw(raw).unwrap(), item).unwrap();
    }
    let points = StatPoints::new(silkroad_game_base::Stats::new(100, 100), 0);
    let stats = |live: &PlayerInventory| compute_player_combat_stats(20, &points, Some(live), None, None);
    let bare = stats(&live);
    assert_eq!(equipment_bonuses(Some(&live)).strength, 0);
    assert!(matches!(dress(&mut live, 22, 0), Err(DifferentSex)));
    for raw in [17, 18, 19, 20] {
        dress(&mut live, raw, 0).unwrap();
    }
    let blue = equipment_bonuses(Some(&live));
    assert_eq!((blue.strength, blue.intelligence, blue.hp, blue.mp), (12, 2, 150, 150));
    assert_eq!((blue.hit_pct, blue.parry_pct, blue.damage_pct, blue.absorb_pct, blue.ignore_defense_pct), (5, 5, 5, 5, 2));
    assert_eq!((blue.hp_recovery_pct, blue.mp_recovery_pct), (50, 25));
    let worn = stats(&live);
    assert!((worn.hit_rate - bare.hit_rate * 1.05).abs() < 0.01);
    assert!((worn.parry_rate - bare.parry_rate * 1.05).abs() < 0.01);
    assert!(worn.phy_atk_min > bare.phy_atk_min);
    // The wing dress has no place for an attachment.
    assert!(matches!(dress(&mut live, 21, 1), Err(EquipItemErr)));
    for (avatar, raw) in [(0, 17), (1, 18), (3, 20)] {
        undress(&mut live, avatar, raw).unwrap();
    }
    assert!(live.equipment_items().next().is_none(), "the attachment left with the dress");
    let blue = equipment_bonuses(Some(&live));
    assert_eq!((blue.strength, blue.hp_recovery_pct, blue.mp_recovery_pct), (0, 0, 0));
    assert_eq!(stats(&live).hit_rate, bare.hit_rate);
}
