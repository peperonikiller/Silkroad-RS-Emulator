use super::*;
use silkroad_data::itemdata::RefItemData;
use silkroad_game_base::ChangeTracked;

fn reference(id: u32, class: u8, part: u8, max: u8) -> &'static RefItemData {
    let mut row = vec!["0".to_owned(); 160];
    for (column, value) in
        [(0, 1), (1, id), (9, 3), (10, 1), (11, class.into()), (12, part.into()), (57, 1), (58, 2), (158, max.into())]
    {
        row[column] = value.to_string();
    }
    row[2] = format!("ITEM_{id}");
    Box::leak(Box::new(row.join("\t").parse().unwrap()))
}

fn item(class: u8, part: u8, max: u8) -> Item {
    Item {
        reference: reference(100 + u32::from(part), class, part, max),
        type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
        variance: Some(0),
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
    }
}

fn catalog() -> Catalog {
    let mut catalog = Catalog::default();
    catalog.add_options(
        "1\t246\tMATTR_AVATAR_STR\t+\t1\t1.0\t0\t9\t1\t1\t1\t0\n\
         1\t250\tMATTR_AVATAR_HP\t+\t1\t1.0\t0\t9\t1\t150\t150\t0\n\
         1\t251\tMATTR_AVATAR_MP\t+\t1\t1.0\t0\t9\t1\t150\t150\t0\n\
         0\t252\tMATTR_AVATAR_OFF\t+\t1\t1.0\t0\t9\t1\t5\t5\t0\n\
         1\t232\tMATTR_STR_AVATAR\t+\t1\t1.0\t0\t9\t1\t1\t9\t0",
    );
    catalog.add_assignments(
        "1\t3\t13\t1\tMATTR_AVATAR_STR\tMATTR_AVATAR_MP\txxx\r\n1\t3\t13\t2\tMATTR_AVATAR_STR\tMATTR_AVATAR_HP\tMATTR_AVATAR_OFF\n\
         1\t3\t13\t4\tMATTR_STR_AVATAR\n0\t3\t13\t3\tMATTR_AVATAR_HP\n1\t0\t13\t3\tMATTR_AVATAR_HP",
    );
    catalog
}

#[test]
fn an_option_has_the_fixed_value_of_the_table() {
    let catalog = catalog();
    assert_eq!(catalog.options.len(), 3);
    let dress = catalog.grant(item(13, 2, 2), "MATTR_AVATAR_HP").unwrap();
    assert_eq!(dress.magic_options(), [150 << 32 | 250]);
    let dress = catalog.grant(dress, "MATTR_AVATAR_STR").unwrap();
    assert_eq!(dress.magic_options(), [150 << 32 | 250, 1 << 32 | 246]);
    assert_eq!(catalog.grant(dress, "MATTR_AVATAR_STR").err(), Some(codes::FULL));
}

#[test]
fn only_options_of_the_same_part_fit_and_each_fits_once() {
    let catalog = catalog();
    let hat = item(13, 1, 4);
    for wrong in ["MATTR_AVATAR_HP", "MATTR_AVATAR_OFF", "MATTR_STR_AVATAR", "", "xxx"] {
        assert_eq!(catalog.grant(hat, wrong).err(), Some(codes::WRONG_OPTION), "{wrong}");
    }
    let hat = catalog.grant(hat, "MATTR_AVATAR_MP").unwrap();
    assert_eq!(catalog.grant(hat, "MATTR_AVATAR_MP").err(), Some(codes::WRONG_OPTION));
    // Nothing is assigned to this part.
    assert_eq!(catalog.grant(item(13, 3, 4), "MATTR_AVATAR_HP").err(), Some(codes::WRONG_OPTION));
}

#[test]
fn only_avatars_with_room_accept_an_option() {
    let catalog = catalog();
    for other in [item(13, 4, 4), item(14, 1, 4), item(6, 2, 4), item(1, 1, 4)] {
        assert_eq!(catalog.grant(other, "MATTR_AVATAR_STR").err(), Some(codes::ONLY_AVATARS));
    }
    assert_eq!(catalog.grant(item(13, 1, 0), "MATTR_AVATAR_STR").err(), Some(codes::FULL));
}

#[test]
fn the_plan_changes_one_bag_slot_and_no_gold() {
    let mut bag = PlayerInventory::for_test(40);
    for raw in [6, 20] {
        let slot = bag.slot_from_raw(raw).unwrap();
        bag.set_item(slot, item(13, 1, 2)).unwrap();
    }
    let ask = |slot| {
        let request = AvatarOptionRequest { slot, option: "MATTR_AVATAR_STR".into() };
        plan(&catalog(), &bag, GoldPouch::new(9), &request)
    };
    let (mut draft, reply) = ask(20).ok().unwrap();
    assert_eq!((reply.slot, reply.item.content.res_id), (20, 101));
    assert_eq!((draft.gold.amount(), draft.inventory.changes().len()), (9, 1));
    for wrong in [6, 21, 40, 255] {
        assert_eq!(ask(wrong).err(), Some(codes::ONLY_AVATARS), "{wrong}");
    }
}

#[test]
#[ignore = "requires local Media.pk2 for the avatar and combat option tables"]
fn smith_strength_counts_once_only_while_the_dress_is_worn() {
    use crate::comp::player::StatPoints;
    use crate::game::{avatars, combat_stats::build_character_stats_message, equipment::Wearer};
    use silkroad_game_base::{Race, Stats};

    let media = Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), crate::world::BLOWFISH_KEY).unwrap();
    let options = read(&media).unwrap();
    crate::game::alchemy::stones::load(&media).unwrap();
    let reference = crate::world::packed_test_items().find_id(23293).unwrap();
    let mut bag = PlayerInventory::for_test(40);
    let slot = bag.slot_from_raw(17).unwrap();
    bag.set_item(slot, Item { reference, ..item(13, 2, 4) }).unwrap();
    let points = StatPoints::new(Stats::new(60, 60), 0);
    let stats = |bag: &PlayerInventory| build_character_stats_message(40, &points, Some(bag), None, None);
    let bare = stats(&bag);
    let request = AvatarOptionRequest { slot: 17, option: "MATTR_AVATAR_STR".into() };
    let (draft, _) = plan(&options, &bag, GoldPouch::new(100_000), &request).ok().unwrap();
    assert_eq!(draft.gold.amount(), 100_000);
    bag = draft.inventory;
    assert_eq!(stats(&bag).strength, 60);

    let wearer = Wearer::from_model(40, Race::Chinese, "CHAR_CH_MAN_TEST", None);
    // The client requested cell 0 on equip. Removal uses the dress cell.
    for (equip, cell) in [(true, 0), (false, 1), (true, 0)] {
        let mut next = bag.preview();
        avatars::change(&mut next, wearer, 17, cell, equip).unwrap();
        bag.apply_quest_inventory(next);
        let shown = stats(&bag);
        assert_eq!(shown.strength, if equip { 61 } else { 60 });
        assert_eq!(shown.intelligence, bare.intelligence);
        assert_eq!(shown.max_mp, bare.max_mp);
        assert_eq!(shown.max_hp, Stats::new(shown.strength, 60).max_health(40));
        let current = bag.slot_from_raw(if equip { 14 } else { 17 }).unwrap();
        assert_eq!(bag.get_item_at(current).unwrap().magic_options(), [1 << 32 | 246]);
    }
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn packed_tables_give_every_assigned_option_a_value() {
    let media = Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), crate::world::BLOWFISH_KEY).unwrap();
    let catalog = read(&media).unwrap();
    assert_eq!([1, 2, 3].map(|part| catalog.allowed[&part].len()), [6, 20, 2]);
    for code in catalog.allowed.values().flatten() {
        assert!(catalog.options.contains_key(code), "{code}");
    }
    assert_eq!(catalog.options["MATTR_AVATAR_HR"], 5 << 32 | 248);
    let items = crate::world::packed_test_items();
    let most = items.iter().filter(|item| matches!(item.common.type_id, TypeId(3, 1, 13, 1..=3)));
    let mut sizes: Vec<_> = most.map(|item| item.combat.max_magic_options).collect();
    sizes.sort();
    sizes.dedup();
    assert_eq!(sizes, [0, 1, 2, 4]);
}
