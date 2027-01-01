use super::*;
use rand::{rngs::StdRng, SeedableRng};
use silkroad_game_base::{BadStatusType, Stats};

fn catalog() -> Catalog {
    let mut table = Catalog::default();
    for (id, code, target) in [
        (1, "MATTR_DEC_MAXDUR", "weapon"),
        (11, "MATTR_STR", "weapon"),
        (47, IMMORTAL, "weapon"),
        (53, STEADY, "weapon"),
        (59, LUCKY, "weapon"),
        (65, "MATTR_NOT_REPARABLE", "weapon"),
        (80, "MATTR_DUR", "weapon"),
        (234, "MATTR_REPAIR", "weapon"),
        (140, "MATTR_HP", "helm"),
        (212, ASTRAL, "weapon"),
        (377, APE, "weapon"),
        (17, "MATTR_RESIST_FROSTBITE", "accessory"),
        (293, "MATTR_REGENHPMP", "mail"),
        (255, "MATTR_AVATAR_HPRG", "avatar_mail"),
        (256, "MATTR_AVATAR_MPRG", "avatar_helm"),
    ] {
        let mut row = vec!["0".to_string(); 31];
        row[0] = "1".to_owned();
        row[1] = id.to_string();
        row[2] = code.to_owned();
        row[4] = "1".to_owned();
        row[8] = "65538".to_owned();
        row[9] = "196612".to_owned();
        row[10] = if code == "MATTR_DUR" { "327730" } else { "327686" }.to_owned();
        row[29] = target.to_owned();
        row[30] = "1".to_owned();
        table.add_options(&row.join("\t"));
    }
    table.add_assignments("1\t0\t6\t2\tMATTR_STR\tMATTR_DUR\tMATTR_LUCK\tMATTR_ATHANASIA\tMATTR_SOLID");
    table
}

fn reference(kind: TypeId, code: &str, chance: isize) -> RefItemData {
    let mut row = vec!["0".to_string(); 160];
    row[0] = "1".into();
    row[1] = "55".into();
    row[2] = "ITEM_TEST".into();
    for (i, v) in [kind.0, kind.1, kind.2, kind.3].into_iter().enumerate() {
        row[9 + i] = v.to_string();
    }
    row[57] = "1".into();
    row[61] = "1".into();
    row[64] = "20".into();
    row[96] = "50".into();
    row[118] = "1".into();
    row[119] = code.into();
    row[124] = chance.to_string();
    row.join("\t").parse().unwrap()
}

fn sword() -> RefItemData {
    reference(TypeId(3, 1, 6, 2), "", 0)
}

#[test]
fn feather_pen_reports_only_the_option_that_changed() {
    let mut table = catalog();
    table.special = special::Special::parse("", "1\t6\t2\t1\tMATTR_STR\t100", "");
    table.options.get_mut(&11).unwrap().values = vec![3];
    let mut pen = reference(TypeId(3, 3, 11, 18), "", 100);
    pen.params = [1, 100, 3, -1];
    let mut rng = StdRng::seed_from_u64(42);
    let original = [pack(47, 1), pack(11, 2)];
    let roll = table.apply(&sword(), 77, &original, &pen, 0, None, &mut rng).unwrap();
    assert_eq!(roll.magic, [original[0], pack(11, 3)]);
    let changed = roll.changed.unwrap();
    assert_eq!(changed.option_code, "MATTR_STR");
    assert_eq!((changed.before, changed.after), (2, 3));
    let again = table.apply(&sword(), 77, &roll.magic, &pen, 0, None, &mut rng).unwrap();
    assert_eq!(again.magic, roll.magic);
    assert!(again.changed.is_none());
    assert!(table.apply(&sword(), 77, &original[..1], &pen, 0, None, &mut rng).is_none());
}

#[test]
fn protection_requires_immortal_spends_one_charge_and_stops_at_six() {
    let table = catalog();
    let mut rng = StdRng::seed_from_u64(2);
    let mut apply = |code, magic: &[u64]| {
        table.apply(
            &sword(),
            0,
            magic,
            &reference(TypeId(3, 3, 11, 7), code, 100),
            0,
            None,
            &mut rng,
        )
    };
    assert!(apply(ASTRAL, &[]).is_none());
    assert!(apply(LUCKY, &[pack(59, 6)]).is_none());
    let mut magic = apply(IMMORTAL, &[pack(47, 1)]).unwrap().magic;
    assert_eq!(magic, [pack(47, 2)]);
    magic = apply(ASTRAL, &magic).unwrap().magic;
    magic = apply(ASTRAL, &magic).unwrap().magic;
    assert!(apply(ASTRAL, &magic).is_none());
    table.spend(&mut magic, ASTRAL);
    table.spend(&mut magic, IMMORTAL);
    assert_eq!(magic, [pack(47, 1), pack(212, 1)]);
    table.spend(&mut magic, ASTRAL);
    assert_eq!(magic, [pack(47, 1)]);
}

#[test]
fn wrong_target_degree_catalyst_and_capacity_are_rejected_before_roll() {
    let table = catalog();
    let mut rng = StdRng::seed_from_u64(4);
    let mut target = sword();
    let stone = reference(TypeId(3, 3, 11, 1), "MATTR_STR", 50);
    let catalyst = reference(TypeId(3, 3, 11, 17), "", 0);
    let mut apply = |t: &RefItemData, s: &RefItemData, magic: &[u64], cat: Option<&RefItemData>| {
        table.apply(t, 0, magic, s, 0, cat, &mut rng)
    };
    assert!(apply(&target, &stone, &[], Some(&catalyst)).is_none());
    assert!(apply(&target, &stone, &[pack(47, 1); MAX_MAGIC], None).is_none());
    assert!(apply(&target, &stone, &[pack(11, 2); MAX_MAGIC], None).is_some());
    let hp = reference(TypeId(3, 3, 11, 1), "MATTR_HP", 100);
    assert!(apply(&target, &hp, &[], None).is_none());
    let block = reference(TypeId(3, 3, 11, 2), "NATTR_BR", 100);
    assert!(apply(&target, &block, &[], None).is_none());
    target.combat.item_class = 4;
    assert!(apply(&target, &stone, &[], None).is_none());
}

#[test]
fn attribute_changes_only_selected_bits_and_ape_blocks_assimilation() {
    let table = catalog();
    let mut rng = StdRng::seed_from_u64(3);
    let stone = reference(TypeId(3, 3, 11, 2), "NATTR_PA", 50);
    let mut catalyst = reference(TypeId(3, 3, 11, 17), "", 0);
    catalyst.params[1] = 100;
    let original = 0x1234_5678_90ab_cdef;
    let mut changed = false;
    for _ in 0..16 {
        let result = table
            .apply(
                &sword(),
                original,
                &[pack(377, 2)],
                &stone,
                100,
                Some(&catalyst),
                &mut rng,
            )
            .unwrap();
        assert!(result.success);
        assert_eq!(result.magic, [pack(377, 1)]);
        let detail = result.changed.unwrap();
        let quality = |v: u64| (((v >> 20) & 31) * 100 + 15) / 31;
        assert_eq!(detail.option_code, "NATTR_PA");
        assert_eq!(u64::from(detail.before), quality(original));
        assert_eq!(u64::from(detail.after), quality(result.variance));
        assert_eq!((original ^ result.variance) & !(31u64 << 20), 0);
        changed |= original != result.variance;
    }
    assert!(changed);
}

#[test]
fn valid_failed_roll_preserves_gear_and_success_replaces_existing_blue() {
    let table = catalog();
    let mut rng = StdRng::seed_from_u64(8);
    let stone = reference(TypeId(3, 3, 11, 1), "MATTR_STR", 50);
    let magic = [pack(11, 2), pack(47, 1)];
    let mut successes = 0;
    for _ in 0..64 {
        let result = table.apply(&sword(), 123, &magic, &stone, 0, None, &mut rng).unwrap();
        assert_eq!(result.variance, 123);
        if result.success {
            successes += 1;
            assert_eq!(result.magic.len(), 2);
            assert!((1..=6).contains(&table.value(&result.magic, "MATTR_STR")));
            let detail = result.changed.unwrap();
            assert_eq!(detail.option_code, "MATTR_STR");
            assert_eq!((detail.before, detail.after), (2, table.value(&result.magic, "MATTR_STR")));
            assert_eq!(result.magic[1], magic[1]);
        } else {
            assert!(result.changed.is_none());
            assert_eq!(result.magic, magic);
        }
    }
    assert!((1..64).contains(&successes));
}

#[test]
fn a_new_honor_weapon_has_the_five_repairs_of_the_shop() {
    let option = new_repair_option(&catalog(), 1).unwrap();
    assert_eq!(option as u32, 234);
    // The client shows one less than the stored value.
    assert_eq!((option >> 32) - 1, 5);
}

#[test]
fn repair_invalid_gives_one_fixed_durability_bonus() {
    let table = catalog();
    let mut blue = BlueBonuses::default();
    assert!(!blue.repair_invalid);
    assert_eq!(blue.durability(47), 47);
    blue.add_with(&table, &[pack(65, 1)]);
    assert!(blue.repair_invalid);
    assert_eq!(blue.durability(47), 235);
    blue.add_with(&table, &[pack(65, 1)]);
    assert_eq!(blue.durability(47), 235);
    assert_eq!(blue.durability(0), 0);
}

#[test]
fn durability_truncates_the_combined_change_toward_zero() {
    let table = catalog();
    // Official 1.696 tooltips on a 47-point Sagittarius Long Sword.
    for (gain, loss, maximum) in [
        (0, 15, 40), (0, 10, 43), (10, 0, 51), (20, 0, 56),
        (20, 15, 49), (20, 20, 47), (20, 10, 51), (10, 15, 45), (20, 12, 50),
    ] {
        let mut blue = BlueBonuses::default();
        blue.add_with(&table, &[pack(80, gain), pack(1, loss)]);
        assert_eq!(blue.durability(47), maximum, "gain {gain}, loss {loss}");
    }
}

#[test]
fn blues_affect_effective_stats_without_mutating_base_or_repairing_gear() {
    let table = catalog();
    let mut blue = BlueBonuses::default();
    blue.add_with(
        &table,
        &[pack(11, 3), pack(140, 6), pack(80, 50), pack(1, 20), pack(17, 5)],
    );
    let base = Stats::default();
    assert_eq!(blue.limits(base, 1), (236, 200));
    assert_eq!(base.strength(), 20);
    assert_eq!(blue.durability(100), 130);
    assert_eq!(blue.durability(0), 0);
    assert_eq!(blue.duration(BadStatusType::Freezing, 1000), 950);
    assert_eq!(blue.duration(BadStatusType::Frostbite, 1000), 950);
    assert_eq!(blue.duration(BadStatusType::Burn, 1000), 1000);
}

#[test]
fn one_recovery_option_raises_hp_and_mp_and_several_add_up() {
    let table = catalog();
    let mut blue = BlueBonuses::default();
    blue.add_with(&table, &[pack(293, 4)]);
    assert_eq!((blue.hp_recovery_pct, blue.mp_recovery_pct), (4, 4));
    blue.add_with(&table, &[pack(293, 6), pack(11, 1)]);
    assert_eq!((blue.hp_recovery_pct, blue.mp_recovery_pct), (10, 10));
    // Above the highest value of the row (6), or none at all: no effect.
    blue.add_with(&table, &[pack(293, 7), pack(293, 65_540), pack(293, 0)]);
    assert_eq!((blue.hp_recovery_pct, blue.mp_recovery_pct), (10, 10));
    // STR +1 is all that touches the maximums.
    assert_eq!(blue.limits(Stats::default(), 1), (210, 200));
}

#[test]
fn avatar_recovery_options_raise_one_of_the_two_and_add_to_the_armour() {
    let table = catalog();
    let mut blue = BlueBonuses::default();
    blue.add_with(&table, &[pack(255, 5)]);
    assert_eq!((blue.hp_recovery_pct, blue.mp_recovery_pct), (5, 0));
    blue.add_with(&table, &[pack(256, 3)]);
    assert_eq!((blue.hp_recovery_pct, blue.mp_recovery_pct), (5, 3));
    blue.add_with(&table, &[pack(255, 5), pack(293, 4)]);
    assert_eq!((blue.hp_recovery_pct, blue.mp_recovery_pct), (14, 7));
    // Above the highest value of the row (6), or none at all: no effect.
    blue.add_with(&table, &[pack(255, 7), pack(256, 65_540), pack(256, 0)]);
    assert_eq!((blue.hp_recovery_pct, blue.mp_recovery_pct), (14, 7));
    assert_eq!(blue.limits(Stats::default(), 1), (200, 200));
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn packed_recovery_stone_works_while_the_armour_is_worn() {
    use crate::comp::inventory::PlayerInventory;
    use crate::game::combat_stats::equipment_bonuses;
    use silkroad_game_base::{Item, ItemTypeData, MainInventorySlot};
    load_test_catalog();
    let table = CATALOG.get().unwrap();
    let items = crate::world::packed_test_items();
    for (degree, expected) in [
        (1, vec![90, 100, 110]),
        (3, vec![90, 100, 110, 120, 130]),
        (8, vec![140, 150, 160, 170, 180]),
        (12, vec![180, 190, 200, 210, 220]),
        (17, vec![180, 190, 200, 210, 220]),
    ] {
        assert_eq!(table.option("MATTR_REGENHPMP", degree).unwrap().values, expected, "degree {degree}");
    }
    let stone = items.find_id(23467).unwrap();
    assert_eq!(stone.stone_option.as_deref(), Some("MATTR_REGENHPMP"));
    let degree = stone.params[0];
    let mail = items
        .iter()
        .find(|i| {
            i.common.service
                && matches!(i.common.type_id, TypeId(3, 1, 1..=3, 3))
                && isize::from(i.combat.degree()) == degree
        })
        .unwrap();
    let mut rng = StdRng::seed_from_u64(9);
    let magic = (0..200)
        .find_map(|_| table.apply(mail, 0, &[], stone, 0, None, &mut rng).filter(|r| r.success && !r.magic.is_empty()))
        .unwrap()
        .magic;
    let value = table.value(&magic, "MATTR_REGENHPMP") as u16;
    assert!(table.option("MATTR_REGENHPMP", degree as u8).unwrap().values.contains(&value));

    let mut armour = Item {
        reference: mail,
        type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
        variance: None,
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
    };
    armour.set_magic(&magic);
    let rate = |inv: &PlayerInventory| {
        let blue = equipment_bonuses(Some(inv));
        (blue.hp_recovery_pct, blue.mp_recovery_pct)
    };
    let (bag, chest) = (MainInventorySlot::from_raw(17).unwrap(), MainInventorySlot::from_raw(1).unwrap());
    let mut inv = PlayerInventory::for_test(22);
    inv.set_item(bag, armour).unwrap();
    assert_eq!(rate(&inv), (0, 0));
    inv.remove_from_slot(bag);
    inv.set_item(chest, armour).unwrap();
    assert_eq!(rate(&inv), (value, value));
    assert!(inv.set_durability(chest, 0));
    assert_eq!(rate(&inv), (0, 0));
    assert!(inv.set_durability(chest, 1));
    assert_eq!(rate(&inv), (value, value));
    inv.remove_from_slot(chest);
    assert_eq!(rate(&inv), (0, 0));
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn packed_stones_and_worn_stats() {
    use crate::comp::{inventory::PlayerInventory, player::StatPoints};
    use crate::game::combat_stats::build_character_stats_message;
    use silkroad_game_base::{Item, ItemTypeData, MainInventorySlot};
    load_test_catalog();
    let table = CATALOG.get().unwrap();
    let items = crate::world::packed_test_items();
    let item = |id| items.find_id(id).unwrap();
    let mut rng = StdRng::seed_from_u64(4);
    let mut apply = |target, stone, magic: &[u64], catalyst: Option<u32>| {
        apply_with_catalyst(item(target), 0, magic, item(stone), 0, catalyst.map(item), &mut rng)
    };
    assert_eq!(table.option("MATTR_STR", 11).unwrap().values, [1, 2, 3, 4, 6, 7]);
    assert!(apply(71, 6680, &[], None).is_none());
    assert!(apply(71, 6883, &[], None).is_none());
    let immortal = apply(71, 6847, &[], None).unwrap().magic;
    let magic = apply(71, 6883, &immortal, None).unwrap().magic;
    assert!(protection(&magic).has_astral);
    assert!(apply(71, 7027, &[], None).is_none());
    assert!(apply(251, 7027, &[], Some(40968)).unwrap().success);
    assert!(apply(71, 6895, &[], Some(40968)).unwrap().success);
    let result = apply(71, 6679, &magic, Some(40968)).unwrap();
    let strength = table.value(&result.magic, "MATTR_STR") as u16;
    assert!((1..=3).contains(&strength));
    let mut weapon = Item {
        reference: item(71),
        type_data: ItemTypeData::Equipment {
            upgrade_level: 0,
            durability: None,
        },
        variance: None,
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
    };
    weapon.set_magic(&result.magic);
    let mut inv = PlayerInventory::for_test(22);
    let points = StatPoints::new(Stats::default(), 0);
    let stats = |inv: &PlayerInventory| build_character_stats_message(1, &points, Some(inv), None, None);
    let slot = MainInventorySlot::from_raw(6).unwrap();
    inv.set_item(slot, weapon).unwrap();
    assert_eq!(stats(&inv).strength, 20 + strength);
    assert_eq!(stats(&inv).max_hp, u32::from(20 + strength) * 10);
    assert!(inv.set_durability(slot, 0));
    assert_eq!(stats(&inv).strength, 20);
    assert_eq!(stats(&inv).max_hp, 200);
    assert_eq!(points.stats().strength(), 20);
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn packed_random_and_job_stones_preserve_unrelated_options() {
    load_test_catalog();
    let items = crate::world::packed_test_items();
    let item = |id| items.find_id(id).unwrap();
    let mut rng = StdRng::seed_from_u64(810);
    let mut apply =
        |target, stone, magic: &[u64]| apply_with_catalyst(item(target), 77, magic, item(stone), 0, None, &mut rng);
    let original = [pack(47, 1), pack(11, 2), pack(11, 1)];
    let first = apply(71, 42745, &original).unwrap();
    assert_eq!(first.variance, 77);
    assert_eq!(first.magic[0], original[0]);
    assert!((2..=MAX_MAGIC).contains(&first.magic.len()));
    let second = apply(71, 42746, &original).unwrap();
    assert_eq!(second.magic.len(), original.len());
    assert_eq!(second.magic[0], original[0]);
    let third = apply(71, 42747, &original).unwrap();
    assert_eq!(third.magic.len(), original.len());
    assert_eq!(third.magic[0], original[0]);
    assert!(third.magic[1..].iter().all(|&v| v as u32 == 11));
    assert!(apply(71, 42747, &original[..1]).is_none());
    let job = apply(34290, 35663, &[]).unwrap();
    assert_eq!(job.magic, [pack(393, 1)]);
    assert!(apply(34290, 35664, &[]).is_none());
    assert!(apply(34290, 35668, &job.magic).is_none());
    assert!(apply(71, 35663, &[]).is_none());
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn packed_ordinary_stones_have_a_compatible_target() {
    load_test_catalog();
    let table = CATALOG.get().unwrap();
    let items = crate::world::packed_test_items();
    let mut rng = StdRng::seed_from_u64(30);
    let gear: Vec<_> = items
        .iter()
        .filter(|r| r.common.service && matches!(r.common.type_id, TypeId(3, 1, 1..=6 | 9..=12 | 14, _)))
        .collect();
    let mut n = 0;
    let mut missing = Vec::new();
    for stone in items
        .iter()
        .filter(|r| r.common.service && matches!(r.common.type_id, TypeId(3, 3, 11, 1 | 2 | 7)))
    {
        n += 1;
        let mut charges = Vec::new();
        if stone.stone_option.as_deref() == Some(ASTRAL) {
            if let Some(immortal) = table.option(IMMORTAL, stone.params[0] as u8) {
                charges.push(pack(immortal.id, 1));
            }
        }
        if !gear.iter().any(|target| {
            isize::from(target.combat.degree()) == stone.params[0]
                && table.apply(target, 0, &charges, stone, 0, None, &mut rng).is_some()
        }) {
            missing.push(&stone.common.id);
        }
    }
    assert_eq!(n, 820);
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn drops_only_roll_compatible_positive_blues_without_duplicates() {
    let table = catalog();
    let weapon = sword();
    let mut rng = StdRng::seed_from_u64(54);
    let mut blue = 0;
    for _ in 0..10000 {
        let mut magic = [0; MAX_MAGIC];
        roll_drop_blues(&table, &weapon, &mut magic, &mut rng);
        assert_eq!(magic[1..], [0; MAX_MAGIC - 1]);
        if magic[0] != 0 {
            blue += 1;
            assert_eq!(magic[0] as u32, 11);
            assert!((1..=6).contains(&(magic[0] >> 32)));
        }
    }
    assert!((2300..2700).contains(&blue));
}
