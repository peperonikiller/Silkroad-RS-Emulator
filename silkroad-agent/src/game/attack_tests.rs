use super::*;
use silkroad_game_base::{ChangeTracked, InventoryChange};

fn skill(id: u32) -> &'static RefSkillData {
    crate::world::packed_test_skills().find_id(id).unwrap()
}

fn equip(bag: &mut PlayerInventory, slot: u8, id: u32, count: u16) {
    let reference = crate::world::packed_test_items().find_id(id).unwrap();
    let item = Item {
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
        reference,
        type_data: if matches!(reference.common.type_id, TypeId(3, 3, 4, _)) {
            ItemTypeData::Consumable { amount: count }
        } else {
            ItemTypeData::Equipment {
                upgrade_level: 0,
                durability: None,
            }
        },
        variance: None,
    };
    bag.set_item(MainInventorySlot::from_raw(slot).unwrap(), item).unwrap();
}

#[test]
fn attack_cost_checks_both_vitals_before_any_debit() {
    let cost = Cost {
        hp: 8,
        mp: 12,
        ammo: None,
    };
    let mut hp = Health::new(8);
    let mut mp = Mana::with_max(12);
    assert!(matches!(
        cost.pay(&mut hp, Some(&mut mp), None),
        Err(Error::InsufficientHP)
    ));
    assert_eq!((hp.current_health, mp.current_mana), (8, 12));
    assert!(hp.change.is_none() && mp.change.is_none());
    let mut hp = Health::new(9);
    assert!(matches!(cost.pay(&mut hp, None, None), Err(Error::InsufficientMP)));
    assert_eq!(hp.current_health, 9);
    assert_eq!(cost.pay(&mut hp, Some(&mut mp), None).unwrap(), None);
    assert_eq!((hp.current_health, mp.current_mana), (1, 0));
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 for the 1.696 ammunition table"]
fn attack_ammunition_variants_use_their_packed_type() {
    let mut bag = PlayerInventory::for_test(20);
    let hp = Health::new(100);
    let mp = Mana::with_max(100);
    let arrow = Cost::for_attack(skill(70), true);
    let bolt = Cost::for_attack(skill(7909), true);
    let mut tested = 0;
    for row in crate::world::packed_test_items().iter() {
        let TypeId(3, 3, 4, variant @ (1 | 2)) = row.common.type_id else {
            continue;
        };
        equip(&mut bag, 7, row.common.ref_id, row.max_stack_size);
        assert_eq!(arrow.check(&hp, Some(&mp), Some(&bag)).is_ok(), variant == 1);
        assert_eq!(bolt.check(&hp, Some(&mp), Some(&bag)).is_ok(), variant == 2);
        tested += 1;
    }
    assert!(tested >= 13);
}

#[tokio::test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL and SILKROAD_MEDIA_PK2, temporary tables only"]
async fn attack_ammunition_last_bolt_saves_and_the_reserve_follows() {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .after_connect(|conn, _| {
            Box::pin(async move {
                sqlx::query("SET search_path=pg_temp,pg_catalog").execute(conn).await?;
                Ok(())
            })
        })
        .connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TEMP TABLE character_items (character_id int, slot smallint, item_obj_id int,
         upgrade_level smallint, variance bigint, amount smallint, durability int, magic bigint[] DEFAULT '{}', advanced smallint DEFAULT 0, sockets bigint[] DEFAULT '{-1,-1,-1}', PRIMARY KEY(character_id,slot));
         INSERT INTO character_items VALUES (11,7,10376,0,NULL,6,NULL), (11,17,10376,0,NULL,99,NULL)",
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut bag = PlayerInventory::for_test(45);
    equip(&mut bag, 6, 10733, 1);
    equip(&mut bag, 7, 10376, 6);
    equip(&mut bag, 17, 10376, 99);
    let mut hp = Health::new(10000);
    let mut mp = Mana::with_max(10000);
    let cost = Cost::for_attack(skill(8130), true);
    for expected in [3, 0] {
        assert_eq!(
            cost.pay(&mut hp, Some(&mut mp), Some(&mut bag)).unwrap(),
            Some(expected)
        );
        crate::comp::inventory::save_inventory(&pool, 11, &bag.changes(), None)
            .await
            .unwrap();
        let rows = sqlx::query_as::<_, (i16, i16)>("SELECT slot,amount FROM character_items ORDER BY slot")
            .fetch_all(&pool)
            .await
            .unwrap();
        if expected == 3 {
            assert_eq!(rows, [(7, 3), (17, 99)]);
        } else {
            assert_eq!(rows, [(17, 99)]);
        }
    }
    assert!(matches!(
        cost.pay(&mut hp, Some(&mut mp), Some(&mut bag)),
        Err(Error::InsufficientAmmunition)
    ));
    assert!(bag.changes().is_empty());
    let rows = |pool: sqlx::PgPool| async move {
        sqlx::query_as::<_, (i16, i16)>("SELECT slot,amount FROM character_items ORDER BY slot").fetch_all(&pool).await.unwrap()
    };
    assert!(cost.reload(&mut bag, None).is_some());
    crate::comp::inventory::save_inventory(&pool, 11, &bag.changes(), None).await.unwrap();
    assert_eq!(rows(pool.clone()).await, [(7, 99)]);
    // The last shot and the new stack in one save, then a rest of two that changes places.
    let tracked = |bag: &mut PlayerInventory, slot, amount| {
        equip(bag, slot, 10376, amount);
        let place = bag.slot_from_raw(slot).unwrap();
        let bolts = *bag.get_item_at(place).unwrap();
        bag.put_item_at(place, bolts).unwrap();
    };
    tracked(&mut bag, 7, 3);
    tracked(&mut bag, 18, 5);
    crate::comp::inventory::save_inventory(&pool, 11, &bag.changes(), None).await.unwrap();
    for (hand, left) in [(vec![(7, 5)], 0), (vec![(7, 40), (30, 2)], 2)] {
        if left == 2 {
            tracked(&mut bag, 30, 40);
        }
        assert_eq!(cost.pay(&mut hp, Some(&mut mp), Some(&mut bag)).unwrap(), Some(left));
        assert!(cost.reload(&mut bag, None).is_some());
        crate::comp::inventory::save_inventory(&pool, 11, &bag.changes(), None).await.unwrap();
        assert_eq!(rows(pool.clone()).await, hand);
    }
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 for the 1.696 gear and skill tables"]
fn attack_ammunition_reload_takes_the_next_stack_that_is_enough() {
    // Plain arrows, quiver, bolts, shield.
    const ARROW: u32 = 62;
    const QUIVER: u32 = 3823;
    const BOLT: u32 = 10376;
    let one = Cost::for_attack(skill(70), true);
    let three = Cost::for_attack(skill(8130), true);
    let arrow = *{
        let mut bag = PlayerInventory::for_test(45);
        equip(&mut bag, 7, ARROW, 1);
        bag
    }
    .get_equipment_item(EquipmentSlot::SecondaryWeapon)
    .unwrap();
    for (cost, hand, reserve, expected) in [
        // The item that ran out comes first, then the lowest slot of its kind.
        (one, None, vec![(17, BOLT, 9), (18, QUIVER, 500), (20, ARROW, 7), (19, ARROW, 8)], Some((19, 8))),
        (one, None, vec![(17, BOLT, 9), (21, QUIVER, 500)], Some((21, 500))),
        (one, None, vec![(17, BOLT, 9)], None),
        (one, None, vec![], None),
        // Enough in the hand, or something the player chose.
        (one, Some((ARROW, 1)), vec![(17, ARROW, 9)], None),
        (one, Some((BOLT, 1)), vec![(17, ARROW, 9)], None),
        (one, Some((251, 1)), vec![(17, ARROW, 9)], None),
        // Three bolts for one shot: a rest is replaced only by a stack that is enough.
        (three, Some((BOLT, 2)), vec![(17, BOLT, 2), (18, BOLT, 3)], Some((18, 3))),
        (three, Some((BOLT, 2)), vec![(17, BOLT, 2)], None),
        (three, None, vec![(17, BOLT, 2), (18, BOLT, 3)], Some((18, 3))),
        (three, None, vec![(17, BOLT, 2)], Some((17, 2))),
    ] {
        let mut bag = PlayerInventory::for_test(45);
        for &(slot, id, count) in &reserve {
            equip(&mut bag, slot, id, count);
        }
        if let Some((id, count)) = hand {
            equip(&mut bag, 7, id, count);
        }
        bag.changes();
        let update = cost.reload(&mut bag, Some(&arrow));
        let Some((source, amount)) = expected else {
            assert!(update.is_none() && bag.changes().is_empty(), "{reserve:?}");
            continue;
        };
        assert!(
            matches!(&update, Some(InventoryOperationResult::Success(InventoryOperationResponseData::UpdateSlots {
                source_slot, target_slot: 7, amount: moved, additional,
            })) if (*source_slot, *moved) == (source, amount) && additional.is_empty()),
            "{reserve:?} {update:?}"
        );
        let at = |slot| bag.get_item_at(MainInventorySlot::from_raw(slot).unwrap()).map(Item::stack_size);
        assert_eq!((at(7), at(source)), (Some(amount), hand.map(|(_, count)| count)));
        assert!(cost.reload(&mut bag, Some(&arrow)).is_none() || amount < 3);
    }
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 for the 1.696 gear and skill tables"]
fn attack_equipment_gates_and_mid_draw_changes() {
    let mut bag = PlayerInventory::for_test(20);
    assert!(check_hands(skill(1), &bag).is_ok());
    assert!(matches!(check_hands(skill(2), &bag), Err(Error::InvalidWeapon)));
    for sword in [71, 107] {
        equip(&mut bag, 6, sword, 1);
        assert!(check_hands(skill(2), &bag).is_ok());
        assert!(check_hands(skill(34174), &bag).is_ok());
        assert!(!Cost::for_attack(skill(2), true).uses_ammo());
        assert!(matches!(check_hands(skill(27), &bag), Err(Error::InvalidWeapon)));
        assert!(matches!(check_hands(skill(1), &bag), Err(Error::InvalidWeapon)));
    }
    equip(&mut bag, 7, 251, 1);
    check_hands(skill(27), &bag).unwrap();
    assert!(matches!(check_hands(skill(35585), &bag), Err(Error::InvalidWeapon)));
    assert!(bag.set_durability(MainInventorySlot::from_raw(7).unwrap(), 0));
    assert!(matches!(check_hands(skill(27), &bag), Err(Error::WeaponBroken)));
    check_hands(skill(2), &bag).unwrap();
    equip(&mut bag, 6, 215, 1);
    equip(&mut bag, 7, 62, 2);
    check_hands(skill(70), &bag).unwrap();
    assert!(bag.set_durability(MainInventorySlot::from_raw(6).unwrap(), 0));
    assert!(matches!(check_hands(skill(70), &bag), Err(Error::WeaponBroken)));
    equip(&mut bag, 6, 71, 1);
    assert!(matches!(check_hands(skill(70), &bag), Err(Error::InvalidWeapon)));
    assert_eq!(
        bag.get_equipment_item(EquipmentSlot::SecondaryWeapon)
            .unwrap()
            .stack_size(),
        2
    );
    equip(&mut bag, 6, 10775, 1);
    check_hands(skill(18601), &bag).unwrap();
    equip(&mut bag, 6, 10739, 1);
    assert!(matches!(check_hands(skill(18601), &bag), Err(Error::InvalidWeapon)));
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 for the 1.696 gear and skill tables"]
fn attack_ammunition_last_stack_wrong_kind_and_multi_bolt_costs() {
    for (id, weapon, ammo, other, count) in [
        (70, 215, 62, 10376, 1),
        (7909, 10733, 10376, 62, 1),
        (8130, 10733, 10376, 62, 3),
        (35966, 10733, 10376, 62, 4),
    ] {
        let skill = skill(id);
        let cost = Cost::for_attack(skill, true);
        assert_eq!(cost.ammo.map(|(_, n)| n), Some(count));
        assert!(!Cost::for_attack(skill, false).uses_ammo());
        let mut bag = PlayerInventory::for_test(20);
        equip(&mut bag, 6, weapon, 1);
        equip(&mut bag, 7, other, 250);
        equip(&mut bag, 17, ammo, 99);
        check_hands(skill, &bag).unwrap();
        let mut hp = Health::new(cost.hp * 2 + 1);
        let mut mp = Mana::with_max(cost.mp * 2);
        assert!(matches!(
            cost.pay(&mut hp, Some(&mut mp), Some(&mut bag)),
            Err(Error::InsufficientAmmunition)
        ));
        assert!(bag.changes().is_empty() && hp.change.is_none() && mp.change.is_none());
        equip(&mut bag, 7, ammo, count * 2);
        cost.check(&hp, Some(&mp), Some(&bag)).unwrap();
        if cost.mp > 0 {
            let mut low = Mana::with_max(cost.mp - 1);
            assert!(matches!(
                cost.pay(&mut hp, Some(&mut low), Some(&mut bag)),
                Err(Error::InsufficientMP)
            ));
            assert!(bag.changes().is_empty() && hp.change.is_none() && low.change.is_none());
        }
        if count > 1 {
            equip(&mut bag, 7, ammo, count - 1);
            assert!(matches!(
                cost.pay(&mut hp, Some(&mut mp), Some(&mut bag)),
                Err(Error::InsufficientAmmunition)
            ));
            assert!(bag.changes().is_empty() && hp.change.is_none() && mp.change.is_none());
            equip(&mut bag, 7, ammo, count * 2);
        }
        let off = MainInventorySlot::from_raw(7).unwrap();
        assert_eq!(cost.pay(&mut hp, Some(&mut mp), Some(&mut bag)).unwrap(), Some(count));
        assert!(matches!(bag.changes().as_slice(), [InventoryChange::ChangeTypeData { slot, .. }] if *slot==off));
        assert_eq!(cost.pay(&mut hp, Some(&mut mp), Some(&mut bag)).unwrap(), Some(0));
        assert!(matches!(bag.changes().as_slice(), [InventoryChange::RemoveItem { slot }] if *slot==off));
        assert!(bag.get_item_at(off).is_none());
        assert_eq!((hp.current_health, mp.current_mana), (1, 0));
        assert!(matches!(
            cost.pay(&mut hp, Some(&mut mp), Some(&mut bag)),
            Err(Error::InsufficientAmmunition)
        ));
        assert!(bag.changes().is_empty());
        assert_eq!(
            bag.get_item_at(MainInventorySlot::from_raw(17).unwrap())
                .unwrap()
                .stack_size(),
            99
        );
    }
}
