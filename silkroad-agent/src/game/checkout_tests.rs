use super::merchant::tests::{request, weapon};
use super::*;
use bevy::ecs::system::SystemState;
use std::sync::Arc;
use tokio::runtime::Runtime;

#[path = "storage_checkout_tests.rs"]
mod storage_items;

fn fixture() -> PlayerInventory {
    let mut inventory = PlayerInventory::for_test(20);
    inventory.wear.hits = 4;
    for (slot, durability) in [(6, 0), (17, 60)] {
        let target = inventory.slot_from_raw(slot).unwrap();
        inventory.set_item(target, weapon(durability)).unwrap();
    }
    inventory
}

fn quote(inventory: &PlayerInventory, gold: GoldPouch) -> (Draft, Receipt) {
    let mut draft = Draft::new(inventory, gold);
    let (cost, updates) = repair(&mut draft.inventory, &mut draft.gold, 73, request(None)).unwrap();
    assert_eq!(cost, 497);
    assert_eq!(updates.iter().map(|i| i.slot).collect::<Vec<_>>(), [6, 17]);
    (draft, Receipt::Repair(updates))
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn honor_repair_refreshes_only_changed_magic_options() {
    crate::game::alchemy::stones::load_test_catalog();
    let items = crate::world::packed_test_items();
    for (limit, expected_pickups) in [(0, 0), ((2u64 << 32) | 241, 1)] {
        let mut inv = PlayerInventory::for_test(49);
        let slot = inv.slot_from_raw(17).unwrap();
        let mut blade = weapon(7);
        blade.reference = items.find_id(23388).unwrap();
        blade.variance = Some(0);
        blade.magic[0] = limit;
        inv.set_item(slot, blade).unwrap();
        let mut draft = Draft::new(&inv, GoldPouch::new(10_000));
        let (_, updates) = repair(&mut draft.inventory, &mut draft.gold, 95, request(Some(17))).unwrap();
        draft.refresh_repair_limits(&inv, &updates);
        assert_eq!(updates.len(), 1);
        assert_eq!((updates[0].slot, updates[0].durability), (17, 78));
        assert_eq!(draft.debits.len(), expected_pickups);
    }
}

#[test]
fn legacy_zero_durability_matches_only_consumables_and_only_at_the_same_count() {
    let mut item = weapon(0);
    let broken = ExpectedItem::at(17, &item);
    item.type_data = ItemTypeData::Equipment { upgrade_level: 7, durability: None };
    let full = ExpectedItem::at(17, &item);
    assert!(!full.matches(broken.row.clone()));
    assert!(!broken.matches(full.row.clone()));

    item.type_data = ItemTypeData::Consumable { amount: 3 };
    let stack = ExpectedItem::at(17, &item);
    let mut row = stack.row.clone();
    assert!(stack.matches(row.clone()));
    row.durability = Some(1);
    assert!(!stack.matches(row.clone()));
    row.durability = Some(0);
    assert!(stack.matches(row.clone()));
    row.amount -= 1;
    assert!(!stack.matches(row));
}

fn app() -> App {
    let mut app = App::new();
    app.init_resource::<Pending>()
        .init_resource::<Time>()
        .init_resource::<ProgressionWrites>()
        .init_resource::<VitalWrites>()
        .add_message::<ClientDisconnectedEvent>()
        .add_systems(Update, finish);
    app
}

fn verify(app: &mut App, e: Entity, gold: u64, durability: [u32; 2], history: usize) {
    assert_eq!(app.world().get::<GoldPouch>(e).unwrap().amount(), gold);
    let mut bag = app.world_mut().get_mut::<PlayerInventory>(e).unwrap();
    assert!(
        bag.changes().is_empty(),
        "a committed edit must not be saved a second time"
    );
    assert_eq!(bag.wear.hits, 4);
    assert_eq!(bag.sold.len(), history);
    assert_eq!(
        [6, 17].map(|s| {
            bag.get_item_at(bag.slot_from_raw(s).unwrap())
                .map_or(u32::MAX, Item::durability)
        }),
        durability
    );
}

/// Only a scroll that was really paid lets the player rise.
#[test]
fn a_paid_resurrection_scroll_raises_the_player() {
    use crate::game::boosters::{Reply, Risen};
    let runtime = Arc::new(Runtime::new().unwrap());
    let tasks = TaskCreator::from(runtime.clone());
    for (outcome, rises) in [(Outcome::Saved, true), (Outcome::RolledBack, false)] {
        let mut app = app();
        let (bag, gold) = (fixture(), GoldPouch::new(0));
        let draft = Draft::new(&bag, gold);
        let entity = app.world_mut().spawn((bag, gold)).id();
        let mut vitals = VitalWrites::default();
        let write = ProgressionWrites::default().enqueue_wallet(&mut vitals, &tasks, 1, 11, async move { outcome }).unwrap();
        let used = silkroad_protocol::inventory::ItemUseResponse::Success { slot: 17, remaining_amount: 2, type_id: [0; 4] };
        let receipt = Receipt::Scroll(Reply::Rise { used, experience: 60 });
        app.world_mut().resource_mut::<Pending>().0.push(Order { entity, draft, receipt, write, discarding: false });
        app.insert_resource(vitals);
        let start = std::time::Instant::now();
        while !app.world().resource::<Pending>().0.is_empty() {
            assert!(start.elapsed() < Duration::from_secs(5));
            app.update();
            std::thread::yield_now();
        }
        assert_eq!(app.world().entity(entity).get::<Risen>().map(|risen| risen.0), rises.then_some(60));
    }
}

#[test]
fn merchant_holds_inventory_and_wallet_until_reconciliation_or_final_disconnect() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let tasks = TaskCreator::from(runtime.clone());
    let _guard = runtime.enter();
    for outcome in [Outcome::Saved, Outcome::RolledBack, Outcome::Reload] {
        let saved = matches!(outcome, Outcome::Saved);
        let reload = matches!(outcome, Outcome::Reload);
        let mut app = app();
        let mut inv = fixture();
        let gold = GoldPouch::new(500);
        let (draft, receipt) = quote(&inv, gold);
        inv.quest_pending = true;
        let entity = app.world_mut().spawn((inv, gold)).id();
        let mut writes = ProgressionWrites::default();
        let mut vitals = VitalWrites::default();
        let (open, wait) = tokio::sync::oneshot::channel();
        let write = writes
            .enqueue_wallet(&mut vitals, &tasks, 1, 11, async move {
                wait.await.unwrap();
                outcome
            })
            .unwrap();
        app.world_mut().resource_mut::<Pending>().0.push(Order {
            entity,
            draft,
            receipt,
            write,
            discarding: false,
        });
        app.insert_resource(vitals);
        app.update();
        verify(&mut app, entity, 500, [0, 60], 0);
        assert!(app.world().get::<PlayerInventory>(entity).unwrap().busy());
        assert!(writes
            .enqueue_wallet(
                &mut app.world_mut().resource_mut::<VitalWrites>(),
                &tasks,
                1,
                11,
                async {}
            )
            .is_none());
        open.send(()).unwrap();
        let start = std::time::Instant::now();
        while !app.world().resource::<Pending>().0.is_empty() {
            assert!(start.elapsed() < Duration::from_secs(5));
            app.update();
            if reload
                && app
                    .world()
                    .resource::<Pending>()
                    .0
                    .first()
                    .is_some_and(|o| o.discarding)
            {
                assert_eq!(
                    app.world_mut()
                        .resource_mut::<Messages<ClientDisconnectedEvent>>()
                        .drain()
                        .map(|msg| msg.0)
                        .collect::<Vec<_>>(),
                    [entity]
                );
                verify(&mut app, entity, 500, [0, 60], 0);
                assert!(writes
                    .enqueue_wallet(
                        &mut app.world_mut().resource_mut::<VitalWrites>(),
                        &tasks,
                        1,
                        11,
                        async {}
                    )
                    .is_none());
                app.world_mut().despawn(entity);
            }
            std::thread::yield_now();
        }
        if !reload {
            assert!(!app.world().get::<PlayerInventory>(entity).unwrap().busy());
            verify(
                &mut app,
                entity,
                if saved { 3 } else { 500 },
                if saved { [62, 62] } else { [0, 60] },
                0,
            );
        }
        let mut vitals = app.world_mut().resource_mut::<VitalWrites>();
        writes
            .enqueue_wallet(&mut vitals, &tasks, 1, 11, async {})
            .unwrap()
            .release(&mut vitals);
    }
}

#[test]
fn alchemy_holds_even_an_already_saved_result_until_the_bar_finishes() {
    use crate::game::alchemy::Reply;
    use silkroad_protocol::alchemy::{AlchemyItem, ReinforceResult};
    use silkroad_protocol::inventory::RentInfo;
    let runtime = Arc::new(Runtime::new().unwrap());
    let tasks = TaskCreator::from(runtime.clone());
    let _guard = runtime.enter();
    for success in [0, 1] {
        let mut app = app();
        let mut inv = fixture();
        let gold = GoldPouch::new(500);
        let mut draft = Draft::new(&inv, gold);
        let slot = inv.slot_from_raw(17).unwrap();
        let item = if success == 1 {
            let replacement = weapon(59);
            let data = crate::game::chest::build_item_content_data(&replacement);
            draft.inventory.put_item_at(slot, replacement).unwrap();
            Some(AlchemyItem {
                rent: RentInfo::Empty,
                res_id: data.res_id,
                equipment: data.equipment_data.unwrap(),
            })
        } else {
            draft.inventory.remove_from_slot(slot).unwrap();
            None
        };
        inv.quest_pending = true;
        let entity = app.world_mut().spawn((inv, gold)).id();
        let receipt = Receipt::Alchemy {
            reply: Box::new(Reply::Reinforce(ReinforceResult::Finished {
                success,
                method: 3,
                slot: 17,
                destroyed: (success == 0).then_some(1),
                item,
            })),
            reveal_at: Duration::from_millis(2600),
        };
        let mut writes = ProgressionWrites::default();
        let write = writes
            .enqueue_wallet(&mut app.world_mut().resource_mut::<VitalWrites>(), &tasks, 1, 11, async {
                Outcome::Saved
            })
            .unwrap();
        let start = std::time::Instant::now();
        while write.result.is_empty() {
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::yield_now();
        }
        app.world_mut().resource_mut::<Pending>().0.push(Order {
            entity,
            draft,
            receipt,
            write,
            discarding: false,
        });
        app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(2599));
        app.update();
        let bag = app.world().get::<PlayerInventory>(entity).unwrap();
        assert!(bag.busy());
        assert_eq!(bag.get_item_at(slot).unwrap().durability(), 60);
        assert_eq!(app.world().resource::<Pending>().0.len(), 1);
        app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(1));
        app.update();
        let bag = app.world().get::<PlayerInventory>(entity).unwrap();
        assert!(!bag.busy());
        assert_eq!(bag.get_item_at(slot).map(Item::durability), (success == 1).then_some(59));
        assert!(app.world().resource::<Pending>().0.is_empty());
    }
}

async fn settle(app: &mut App) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !app.world().resource::<Pending>().0.is_empty() {
            app.update();
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
}

#[test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL and SILKROAD_MEDIA_PK2, temporary tables only"]
fn equipment_followups_atomic_swap_stow_and_retry() {
    use crate::game::equipment::{plan_move, Wearer};
    use silkroad_game_base::Race;

    let runtime = Arc::new(Runtime::new().unwrap());
    let tasks = TaskCreator::from(runtime.clone());
    runtime.block_on(async {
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
            "CREATE TEMP TABLE characters (id int PRIMARY KEY, user_id int, deletion_end timestamp, gold bigint);
             CREATE TEMP TABLE character_items (
                character_id int, slot smallint, item_obj_id int, upgrade_level smallint,
                variance bigint, amount smallint, durability int, magic bigint[] DEFAULT '{}', advanced smallint DEFAULT 0, sockets bigint[] DEFAULT '{-1,-1,-1}', PRIMARY KEY(character_id, slot));
             INSERT INTO characters VALUES (11, 7, NULL, 1000);
             INSERT INTO character_items VALUES
                (11,6,71,3,27,1,16), (11,7,251,4,28,1,17), (11,17,215,5,29,1,18)",
        )
        .execute(&pool)
        .await
        .unwrap();
        let items = crate::world::packed_test_items();
        let mut bag = PlayerInventory::for_test(19);
        let slot = |n| MainInventorySlot::from_raw(n).unwrap();
        for (n, id, plus) in [(6, 71, 3), (7, 251, 4), (17, 215, 5)] {
            bag.set_item(
                slot(n),
                Item {
                    magic: [0; 11],
                    advanced: 0,
                    sockets: [-1; 3],
                    reference: items.find_id(id).unwrap(),
                    type_data: ItemTypeData::Equipment {
                        upgrade_level: plus,
                        durability: Some(13 + u32::from(plus)),
                    },
                    variance: Some(24 + u64::from(plus)),
                },
            )
            .unwrap();
        }
        let plan = |bag: &PlayerInventory| {
            let mut draft = Draft::new(bag, GoldPouch::new(1000));
            let who = Wearer::from_model(40, Race::Chinese, "CHAR_CH_MAN_TEST", None);
            // Invalid counts must leave the shield equipped and the stow slot free.
            for amount in [2, u16::MAX] {
                assert!(matches!(
                    plan_move(&mut draft.inventory, who, slot(17), slot(6), amount),
                    Err(InventoryOperationError::InvalidTarget)
                ));
                assert!(draft.inventory.changes().is_empty());
                assert!(draft.inventory.get_item_at(slot(7)).is_some());
                assert!(draft.inventory.get_item_at(slot(18)).is_none());
            }
            let reply = plan_move(&mut draft.inventory, who, slot(17), slot(6), 1).unwrap();
            (draft, Receipt::Trade(reply))
        };
        let (mut draft, _) = plan(&bag);
        let stale = Commit::prepare(7, 11, &bag, &mut draft).unwrap();
        assert_eq!(stale.slots, [6, 7, 17, 18]);
        for sql in [
            "UPDATE character_items SET variance=99 WHERE slot=7",
            "UPDATE character_items SET variance=28 WHERE slot=7;
             INSERT INTO character_items VALUES (11,18,71,1,1,1,1)",
        ] {
            sqlx::raw_sql(sql).execute(&pool).await.unwrap();
            assert!(matches!(stale.write(&pool).await.unwrap(), Outcome::Reload));
        }
        sqlx::raw_sql(
            "DELETE FROM character_items WHERE slot=18;
             ALTER TABLE character_items ADD CONSTRAINT reject_stow CHECK(slot <> 18)",
        )
        .execute(&pool)
        .await
        .unwrap();
        let mut app = app();
        app.insert_resource(DbPool::from(pool.clone())).insert_resource(tasks);
        let e = app.world_mut().spawn((bag, GoldPouch::new(1000))).id();
        let mut state = SystemState::<(Store, Query<&mut PlayerInventory>)>::new(app.world_mut());
        for retry in [false, true] {
            if retry {
                sqlx::query("ALTER TABLE character_items DROP CONSTRAINT reject_stow")
                    .execute(&pool)
                    .await
                    .unwrap();
            }
            let (mut store, mut players) = state.get_mut(app.world_mut()).unwrap();
            let mut live = players.get_mut(e).unwrap();
            let (draft, receipt) = plan(&live);
            assert!(store.start(e, 7, 11, &mut live, draft, receipt).is_ok());
            assert!(live.busy());
            assert_eq!(live.weapon().unwrap().reference.common.ref_id, 71);
            settle(&mut app).await;
            let mut live = app.world_mut().get_mut::<PlayerInventory>(e).unwrap();
            assert!(!live.busy() && live.changes().is_empty());
            let actual = sqlx::query_as::<_, (i16, i32, i16, i64, i32)>(
                "SELECT slot,item_obj_id,upgrade_level,variance,durability FROM character_items ORDER BY slot",
            )
            .fetch_all(&pool)
            .await
            .unwrap();
            if retry {
                assert_eq!(actual, [(6, 215, 5, 29, 18), (17, 71, 3, 27, 16), (18, 251, 4, 28, 17)]);
                assert!(live.get_item_at(slot(7)).is_none());
            } else {
                assert_eq!(actual, [(6, 71, 3, 27, 16), (7, 251, 4, 28, 17), (17, 215, 5, 29, 18)]);
                assert!(live.get_item_at(slot(18)).is_none());
            }
            for (s, id, ..) in actual {
                assert_eq!(
                    live.get_item_at(slot(s as u8)).unwrap().reference.common.ref_id,
                    id as u32
                );
            }
            assert_eq!(app.world().get::<GoldPouch>(e).unwrap().amount(), 1000);
        }
        assert!(matches!(stale.write(&pool).await.unwrap(), Outcome::Reload));
    });
}

#[tokio::test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL, temporary tables only"]
async fn final_pet_sale_checks_the_saved_bag_before_retiring_the_pet() -> Result<(), sqlx::Error> {
    use crate::game::companions::{tests::shop_pet, Companions};
    let pool = merchant_test_pool().await?;
    sqlx::raw_sql(
        "CREATE TEMP TABLE character_pets (
             id bigint PRIMARY KEY, character_id int, scroll_ref int, model_ref int, summoned boolean);
         CREATE TEMP TABLE character_pet_items (pet_id bigint REFERENCES character_pets ON DELETE CASCADE);
         INSERT INTO characters VALUES (11,1,NULL,0);
         INSERT INTO character_items VALUES (11,17,14,0,77,1,NULL);
         INSERT INTO character_pets VALUES (77,11,14,900,false);
         INSERT INTO character_pet_items VALUES (77)",
    ).execute(&pool).await?;

    let (bag, mut keeper) = shop_pet();
    let mut draft = Draft::new(&bag, GoldPouch::new(0));
    let active = Companions::default();
    let reply = merchant::trade(
        &mut draft, 2003,
        InventoryOperationRequest::SellItem { slot: 17, amount: 1, npc_unique_id: 42 },
        Some((Entity::PLACEHOLDER, &keeper, &active)),
    ).unwrap();
    assert!(matches!(reply, InventoryOperationResponseData::RemovedByServer { slot: 17, reason: 0 }));
    assert!(merchant::buyback(&mut draft.inventory, &mut draft.gold, 0).is_err());
    let plan = Commit::prepare(1, 11, &bag, &mut draft).unwrap();
    assert!(matches!(plan.write(&pool).await?, Outcome::Reload));
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM character_pet_items")
        .fetch_one(&pool).await?, 1);
    sqlx::raw_sql("DELETE FROM character_pet_items; UPDATE character_pets SET summoned=true")
        .execute(&pool).await?;
    assert!(matches!(plan.write(&pool).await?, Outcome::Reload));
    sqlx::query("UPDATE character_pets SET summoned=false, character_id=12").execute(&pool).await?;
    assert!(matches!(plan.write(&pool).await?, Outcome::Reload));
    sqlx::query("UPDATE character_pets SET character_id=11").execute(&pool).await?;
    assert!(matches!(plan.write(&pool).await?, Outcome::Saved));
    assert!(matches!(plan.write(&pool).await?, Outcome::Reload));
    draft.pet_sale.unwrap().apply(&mut keeper);
    let scroll = bag.get_item_at(bag.slot_from_raw(17).unwrap()).unwrap();
    assert!(keeper.resting_scroll(scroll).is_none());
    let state = sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT gold,(SELECT count(*) FROM character_items),(SELECT count(*) FROM character_pets)
         FROM characters WHERE id=11",
    ).fetch_one(&pool).await?;
    assert_eq!(state, (5, 0, 0));
    Ok(())
}

pub(in crate::game) async fn merchant_test_pool() -> Result<sqlx::PgPool, sqlx::Error> {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap())
        .await?;
    sqlx::raw_sql(
        "SET search_path=pg_temp,pg_catalog;
         CREATE TEMP TABLE characters (id int PRIMARY KEY, user_id int, deletion_end timestamp, gold bigint);
         CREATE TEMP TABLE character_items (
            character_id int, slot smallint, item_obj_id int, upgrade_level smallint,
            variance bigint, amount smallint, durability int, magic bigint[] DEFAULT '{}',
            advanced smallint DEFAULT 0, sockets bigint[] DEFAULT '{-1,-1,-1}', PRIMARY KEY(character_id, slot))",
    )
    .execute(&pool)
    .await?;
    Ok(pool)
}

#[tokio::test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL and SILKROAD_MEDIA_PK2, temporary tables only"]
async fn offhand_swap_checks_the_return_stack_but_allows_unloading() -> Result<(), sqlx::Error> {
    use crate::game::equipment::{plan_move, Wearer};
    use silkroad_game_base::Race;

    let items = crate::world::packed_test_items();
    for (ammo, weapon, race, model) in [
        (62, 215, Race::Chinese, "CHAR_CH_MAN_TEST"),
        (10376, 10883, Race::European, "CHAR_EU_MAN_TEST"),
    ] {
        let pool = merchant_test_pool().await?;
        sqlx::query("INSERT INTO characters VALUES (11,7,NULL,1000)").execute(&pool).await?;
        sqlx::query(
            "INSERT INTO character_items VALUES
               (11,7,$1,0,0,20,NULL), (11,17,$1,0,27,5,NULL), (11,18,$1,0,NULL,10,NULL)",
        )
        .bind(ammo as i32)
        .execute(&pool)
        .await?;
        // Legacy loadout with ammunition but no weapon. Only unloading is legal.
        let mut bag = PlayerInventory::for_test(20);
        let slot = |n| MainInventorySlot::from_raw(n).unwrap();
        let ammunition = items.find_id(ammo).unwrap();
        for (raw, amount, variance) in [(7, 20, Some(0)), (17, 5, Some(27)), (18, 10, None)] {
            let item = Item {
                reference: ammunition,
                type_data: ItemTypeData::Consumable { amount },
                variance,
                magic: [0; 11],
                advanced: 0,
                sockets: [-1; 3],
            };
            bag.set_item(slot(raw), item).unwrap();
        }
        let who = Wearer::from_model(40, race, model, None);
        let mut draft = Draft::new(&bag, GoldPouch::new(1000));
        assert!(matches!(
            plan_move(&mut draft.inventory, who, slot(7), slot(17), 20),
            Err(InventoryOperationError::EquipItemErr)
        ));
        assert!(matches!(
            plan_move(&mut draft.inventory, who, slot(7), slot(18), 1),
            Err(InventoryOperationError::EquipItemErr)
        ));
        assert!(draft.inventory.changes().is_empty());
        plan_move(&mut draft.inventory, who, slot(7), slot(19), 1).unwrap();
        assert_eq!(draft.inventory.get_item_at(slot(19)).unwrap().stack_size(), 20);

        let bow = Item {
            reference: items.find_id(weapon).unwrap(),
            type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
            variance: Some(0),
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
        };
        bag.set_item(slot(6), bow).unwrap();
        sqlx::query("INSERT INTO character_items VALUES (11,6,$1,0,0,1,NULL)").bind(weapon as i32).execute(&pool).await?;
        let mut draft = Draft::new(&bag, GoldPouch::new(1000));
        assert!(matches!(
            plan_move(&mut draft.inventory, who, slot(7), slot(18), 1),
            Ok(InventoryOperationResponseData::UpdateSlots { amount: 1, .. })
        ));
        let plan = Commit::prepare(7, 11, &bag, &mut draft).unwrap();
        assert!(matches!(plan.write(&pool).await?, Outcome::Saved));
        assert!(matches!(plan.write(&pool).await?, Outcome::Reload));
        let saved = sqlx::query_as::<_, (i16, i16, Option<i64>, i64)>(
            "SELECT slot,amount,variance,gold FROM character_items JOIN characters ON character_id=id ORDER BY slot",
        )
        .fetch_all(&pool)
        .await?;
        assert_eq!(saved, [
            (6, 1, Some(0), 1000),
            (7, 10, None, 1000),
            (17, 5, Some(27), 1000),
            (18, 20, Some(0), 1000),
        ]);
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL and SILKROAD_MEDIA_PK2, temporary tables only"]
async fn zero_gold_sale_and_buyback_still_commit_and_reject_stale_slots() -> Result<(), sqlx::Error> {
    let pool = merchant_test_pool().await?;
    let mut bag = PlayerInventory::for_test(18);
    let gold = GoldPouch::new(0);
    let staff = Item {
        reference: crate::world::packed_test_items().find_id(10960).unwrap(),
        type_data: ItemTypeData::Equipment { upgrade_level: 2, durability: Some(43) },
        variance: Some(0),
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
    };
    bag.set_item(MainInventorySlot::from_raw(17).unwrap(), staff).unwrap();
    sqlx::query("INSERT INTO characters VALUES (11,1,NULL,0)").execute(&pool).await?;
    sqlx::query("INSERT INTO character_items VALUES (11,17,10960,2,0,1,43)").execute(&pool).await?;

    let mut sale = Draft::new(&bag, gold);
    merchant::trade(
        &mut sale, 2003,
        InventoryOperationRequest::SellItem { slot: 17, amount: 1, npc_unique_id: 42 },
        None,
    ).unwrap();
    let plan = Commit::prepare(1, 11, &bag, &mut sale).unwrap();
    assert!(matches!(plan.write(&pool).await?, Outcome::Saved));
    assert!(matches!(plan.write(&pool).await?, Outcome::Reload));
    assert_eq!(sale.gold.amount(), 0);

    let mut restore = Draft::new(&sale.inventory, sale.gold);
    merchant::buyback(&mut restore.inventory, &mut restore.gold, 0).unwrap();
    let plan = Commit::prepare(1, 11, &sale.inventory, &mut restore).unwrap();
    assert!(matches!(plan.write(&pool).await?, Outcome::Saved));
    assert!(matches!(plan.write(&pool).await?, Outcome::Reload));
    let saved = sqlx::query_as::<_, (i64, i32, i16, i32)>(
        "SELECT gold,item_obj_id,upgrade_level,durability FROM characters c
         JOIN character_items i ON i.character_id=c.id WHERE c.id=11 AND slot=17",
    ).fetch_one(&pool).await?;
    assert_eq!(saved, (0, 10960, 2, 43));
    Ok(())
}

#[tokio::test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL and SILKROAD_MEDIA_PK2, temporary tables only"]
async fn honor_points_gold_and_the_item_change_together() -> Result<(), sqlx::Error> {
    let pool = merchant_test_pool().await?;
    sqlx::raw_sql(
        "CREATE TEMP TABLE local_academy (id int, revision int);
         CREATE TEMP TABLE local_academy_member (character_id int, academy_id int);
         CREATE TEMP TABLE local_academy_standing (character_id int, honor int);
         INSERT INTO local_academy VALUES (7,1);
         INSERT INTO local_academy_member VALUES (11,7);
         INSERT INTO local_academy_standing VALUES (11,999);
         INSERT INTO characters VALUES (11,1,NULL,3000000)",
    ).execute(&pool).await?;
    let state = || sqlx::query_as::<_, (i64, i32, i32, i64)>(
        "SELECT gold,(SELECT honor FROM local_academy_standing),(SELECT revision FROM local_academy),
           (SELECT count(*) FROM character_items) FROM characters",
    ).fetch_one(&pool);
    let bag = PlayerInventory::for_test(18);
    let mut buy = Draft::new(&bag, GoldPouch::new(3_000_000));
    let weapon = Item {
        reference: crate::world::packed_test_items().find_id(19617).unwrap(),
        type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
        variance: Some(0),
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
    };
    buy.inventory.put_item_at(MainInventorySlot::from_raw(17).unwrap(), weapon).unwrap();
    buy.gold = GoldPouch::new(300_000);
    buy.honor = 1000;
    let plan = Commit::prepare(1, 11, &bag, &mut buy).unwrap();
    // One point is missing, whatever the agent believed.
    assert!(matches!(plan.write(&pool).await?, Outcome::RolledBack));
    assert_eq!(state().await?, (3_000_000, 999, 1, 0));
    // Enough points, but the gold is not what the agent believed.
    sqlx::raw_sql("UPDATE local_academy_standing SET honor=2500; UPDATE characters SET gold=5").execute(&pool).await?;
    assert!(matches!(plan.write(&pool).await?, Outcome::Reload));
    assert_eq!(state().await?, (5, 2500, 1, 0));
    sqlx::raw_sql("UPDATE characters SET gold=3000000").execute(&pool).await?;
    assert!(matches!(plan.write(&pool).await?, Outcome::Saved));
    assert_eq!(state().await?, (300_000, 1500, 2, 1));
    // A repeated request pays nothing.
    assert!(matches!(plan.write(&pool).await?, Outcome::Reload));
    assert_eq!(state().await?, (300_000, 1500, 2, 1));
    Ok(())
}

#[tokio::test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL and SILKROAD_MEDIA_PK2, temporary tables only"]
async fn six_sales_middle_buyback_rolls_back_and_retries_once() -> Result<(), sqlx::Error> {
    let pool = merchant_test_pool().await?;
    let items = crate::world::packed_test_items();
    let mut bag = PlayerInventory::for_test(30);
    let mut gold = GoldPouch::new(100_000);
    sqlx::query("INSERT INTO characters VALUES (11, 1, NULL, 100000)").execute(&pool).await?;
    // The six-sales probe gives only the fourth dagger a durability roll and wear.
    for plus in 1..=6u8 {
        let slot = 16 + plus;
        let (roll, wear) = if plus == 4 { (528, Some(77)) } else { (0, None) };
        let dagger = Item {
            reference: items.find_id(10739).unwrap(),
            type_data: ItemTypeData::Equipment { upgrade_level: plus, durability: wear },
            variance: Some(roll),
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
        };
        bag.set_item(MainInventorySlot::from_raw(slot).unwrap(), dagger).unwrap();
        sqlx::query("INSERT INTO character_items VALUES (11,$1,10739,$2,$3,1,$4)")
            .bind(i16::from(slot))
            .bind(i16::from(plus))
            .bind(roll as i64)
            .bind(wear.map(|v| v as i32))
            .execute(&pool).await?;
    }
    for slot in 17..=22 {
        let mut sale = Draft::new(&bag, gold);
        let reply = merchant::trade(
            &mut sale, 2003,
            InventoryOperationRequest::SellItem { slot, amount: 1, npc_unique_id: 42 },
            None,
        ).unwrap();
        assert!(matches!(reply, InventoryOperationResponseData::SellItem { buyback_slot, .. }
            if buyback_slot == (slot - 16).min(5)));
        let plan = Commit::prepare(1, 11, &bag, &mut sale).unwrap();
        assert!(matches!(plan.write(&pool).await?, Outcome::Saved));
        bag = sale.inventory;
        gold = sale.gold;
    }
    let stored = || sqlx::query_as::<_, (i16, i32, i16, i64, Option<i32>)>(
        "SELECT slot,item_obj_id,upgrade_level,variance,durability FROM character_items
         WHERE character_id=11 ORDER BY slot",
    ).fetch_all(&pool);
    let balance = || sqlx::query_scalar::<_, i64>("SELECT gold FROM characters WHERE id=11").fetch_one(&pool);
    let history = |bag: &PlayerInventory| bag.sold.iter().map(|(i, _)| i.upgrade_level()).collect::<Vec<_>>();
    assert_eq!(history(&bag), [2, 3, 4, 5, 6]);
    assert!(stored().await?.is_empty());
    assert_eq!(balance().await?, 102_850);

    // Reject the wallet write after inserting the item. Discard the failed draft
    // and retry from live state, just as a fresh request would.
    sqlx::query("ALTER TABLE characters ADD CONSTRAINT reject_debit CHECK (gold = 102850)")
        .execute(&pool).await?;
    let mut failed = Draft::new(&bag, gold);
    merchant::buyback(&mut failed.inventory, &mut failed.gold, 2).unwrap();
    let plan = Commit::prepare(1, 11, &bag, &mut failed).unwrap();
    let err = plan.write(&pool).await.err().expect("debit must fail");
    assert_eq!(err.as_database_error().and_then(|e| e.constraint()), Some("reject_debit"));
    assert!(stored().await?.is_empty());
    assert_eq!(balance().await?, 102_850);
    assert_eq!(history(&bag), [2, 3, 4, 5, 6]);
    sqlx::query("ALTER TABLE characters DROP CONSTRAINT reject_debit").execute(&pool).await?;

    for (index, slot) in [(2, 17), (1, 18)] {
        let mut restore = Draft::new(&bag, gold);
        let reply = merchant::buyback(&mut restore.inventory, &mut restore.gold, index).unwrap();
        assert!(matches!(reply, InventoryOperationResponseData::Buyback { destination, index: i, amount: 1 }
            if destination == slot && i == index));
        let plan = Commit::prepare(1, 11, &bag, &mut restore).unwrap();
        assert!(matches!(plan.write(&pool).await?, Outcome::Saved));
        // Replaying the committed database plan must not charge twice.
        assert!(matches!(plan.write(&pool).await?, Outcome::Reload));
        bag = restore.inventory;
        gold = restore.gold;
        assert_eq!(balance().await?, gold.amount() as i64);
    }
    assert_eq!(history(&bag), [2, 5, 6]);
    assert_eq!(gold.amount(), 101_900);
    assert_eq!(stored().await?, [(17, 10739, 4, 528, Some(77)), (18, 10739, 3, 0, None)]);
    Ok(())
}

#[tokio::test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL and SILKROAD_MEDIA_PK2, temporary tables only"]
async fn npc_repair_cutoff_persists_free_and_paid_gear() -> Result<(), sqlx::Error> {
    let pool = merchant_test_pool().await?;
    let items = crate::world::packed_test_items();
    for (highest, initial, single, all) in [(72, 0, 0, 0), (73, 62, 29, 33), (74, 62, 29, 33)] {
        sqlx::query("INSERT INTO characters VALUES ($1, 1, NULL, $2)")
            .bind(i32::from(highest))
            .bind(if highest == 73 { 61_i64 } else { initial as i64 })
            .execute(&pool)
            .await?;
        let mut bag = PlayerInventory::for_test(20);
        for (slot, id, plus, wear) in [(6, 10775, 3, 40), (17, 10739, 2, 56)] {
            sqlx::query("INSERT INTO character_items VALUES ($1,$2,$3,$4,0,1,$5)")
                .bind(i32::from(highest))
                .bind(i16::from(slot))
                .bind(id as i32)
                .bind(i16::from(plus))
                .bind(wear as i32)
                .execute(&pool)
                .await?;
            bag.set_item(
                MainInventorySlot::from_raw(slot).unwrap(),
                Item {
                    reference: items.find_id(id).unwrap(),
                    type_data: ItemTypeData::Equipment { upgrade_level: plus, durability: Some(wear) },
                    variance: Some(0),
                    magic: [0; 11],
                    advanced: 0,
                    sockets: [-1; 3],
                },
            )
            .unwrap();
        }
        let mut gold = GoldPouch::new(initial);
        let stored = || {
            sqlx::query_as::<_, (i64, i16, i16, Option<i32>)>(
                "SELECT gold,slot,upgrade_level,durability FROM characters JOIN character_items
                 ON id=character_id WHERE id=$1 ORDER BY slot",
            )
            .bind(i32::from(highest))
            .fetch_all(&pool)
        };
        if highest == 74 {
            // A concurrent repair of just the bag dagger leaves the wallet unchanged.
            // The stale quote must not charge for either item or repair the sword.
            let mut stale = Draft::new(&bag, gold);
            let (cost, updates) = repair(&mut stale.inventory, &mut stale.gold, highest, request(None)).unwrap();
            assert_eq!((cost, updates.len()), (62, 2));
            let plan = Commit::prepare(1, u32::from(highest), &bag, &mut stale).unwrap();
            sqlx::query("UPDATE character_items SET durability=NULL WHERE character_id=74 AND slot=17")
                .execute(&pool).await?;
            assert!(matches!(plan.write(&pool).await?, Outcome::Reload));
            assert_eq!(stored().await?, [(62, 6, 3, Some(40)), (62, 17, 2, None)]);

            // Reset the fixture for the independent debit failure.
            sqlx::query("UPDATE character_items SET durability=56 WHERE character_id=74 AND slot=17")
                .execute(&pool).await?;
            // Reject the debit after the item writes, then retry from the untouched live state.
            sqlx::query("ALTER TABLE pg_temp.characters ADD CONSTRAINT reject_repair_debit CHECK (id <> 74 OR gold = 62)")
                .execute(&pool).await?;
            for retry in [false, true] {
                let mut draft = Draft::new(&bag, gold);
                let (cost, updates) = repair(&mut draft.inventory, &mut draft.gold, highest, request(None)).unwrap();
                assert_eq!((cost, updates.len(), draft.gold.amount()), (62, 2, 0));
                let plan = Commit::prepare(1, u32::from(highest), &bag, &mut draft).unwrap();
                if !retry {
                    let err = plan.write(&pool).await.err().expect("repair debit must fail");
                    assert_eq!(err.as_database_error().and_then(|e| e.constraint()), Some("reject_repair_debit"));
                    assert_eq!(stored().await?, [(62, 6, 3, Some(40)), (62, 17, 2, Some(56))]);
                    sqlx::query("ALTER TABLE pg_temp.characters DROP CONSTRAINT reject_repair_debit")
                        .execute(&pool).await?;
                } else {
                    assert!(matches!(plan.write(&pool).await?, Outcome::Saved));
                    assert_eq!(stored().await?, [(0, 6, 3, None), (0, 17, 2, None)]);
                    assert!(matches!(plan.write(&pool).await?, Outcome::Reload));
                    assert_eq!(stored().await?, [(0, 6, 3, None), (0, 17, 2, None)]);
                }
            }
            continue;
        }
        if highest == 73 {
            let mut poor = GoldPouch::new(initial - 1);
            assert_eq!(repair(&mut bag, &mut poor, highest, request(None)).unwrap_err(), 0x180f);
            assert_eq!(poor.amount(), 61);
            assert_eq!(stored().await?, [(61, 6, 3, Some(40)), (61, 17, 2, Some(56))]);
            sqlx::query("UPDATE characters SET gold=62 WHERE id=73").execute(&pool).await?;
        }
        for (target, price, slot, full) in [(Some(6), single, 6, 47), (None, all, 17, 66)] {
            let mut draft = Draft::new(&bag, gold);
            let (cost, updates) = repair(&mut draft.inventory, &mut draft.gold, highest, request(target)).unwrap();
            assert_eq!((cost, updates.len()), (price, 1));
            assert_eq!((updates[0].slot, updates[0].durability), (slot, full));
            let plan = Commit::prepare(1, u32::from(highest), &bag, &mut draft).unwrap();
            assert!(matches!(plan.write(&pool).await?, Outcome::Saved));
            bag = draft.inventory;
            gold = draft.gold;
            let balance = if slot == 6 { all as i64 } else { 0 };
            assert_eq!(gold.amount() as i64, balance);
            let expected = [(balance, 6, 3, None), (balance, 17, 2, (slot == 6).then_some(56))];
            assert_eq!(stored().await?, expected);
            let (again, changes) = repair(&mut bag, &mut gold, highest, request(target)).unwrap();
            assert_eq!((again, changes.len(), gold.amount() as i64), (0, 0, balance));
            assert_eq!(stored().await?, expected);
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL, temporary tables only"]
fn merchant_atomic_repair_sale_buyback_and_rejoin() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let tasks = TaskCreator::from(runtime.clone());
    runtime.block_on(async {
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
            "CREATE TEMP TABLE characters (
                id int PRIMARY KEY, user_id int, deletion_end timestamp, gold bigint CHECK(gold > 0));
            CREATE TEMP TABLE character_items (
                character_id int, slot smallint, item_obj_id int, upgrade_level smallint,
                variance bigint, amount smallint, durability int, magic bigint[] DEFAULT '{}', advanced smallint DEFAULT 0, sockets bigint[] DEFAULT '{-1,-1,-1}', PRIMARY KEY(character_id, slot));
            INSERT INTO characters VALUES (11, 1, NULL, 497);
            ALTER TABLE characters ADD x real, ADD y real, ADD z real, ADD region smallint, ADD rotation smallint,
                ADD current_hp int, ADD current_mp int;
            INSERT INTO character_items VALUES (11,6,71,7,42,1,0), (11,17,71,7,42,1,60)",
        )
        .execute(&pool)
        .await
        .unwrap();

        for (account, balance, sql) in [
            (2, 497, "SELECT 1"),
            (1, 498, "SELECT 1"),
            (1, 497, "UPDATE character_items SET durability=59 WHERE slot=17"),
            (
                1,
                497,
                "UPDATE character_items SET durability=60, variance=99 WHERE slot=17",
            ),
            (
                1,
                497,
                "UPDATE character_items SET variance=42, upgrade_level=4 WHERE slot=17",
            ),
            (
                1,
                497,
                "UPDATE character_items SET upgrade_level=7, magic=ARRAY[4294967297] WHERE slot=17",
            ),
            (
                1,
                497,
                "UPDATE character_items SET magic='{}', advanced=2 WHERE slot=17",
            ),
            (
                1,
                497,
                "UPDATE character_items SET advanced=0, sockets[1]=0 WHERE slot=17",
            ),
            (
                1,
                497,
                "UPDATE character_items SET sockets[1]=-1 WHERE slot=17; UPDATE characters SET deletion_end=NOW()",
            ),
        ] {
            sqlx::raw_sql(sql).execute(&pool).await.unwrap();
            let inv = fixture();
            let (mut draft, _) = quote(&inv, GoldPouch::new(balance));
            let plan = Commit::prepare(account, 11, &inv, &mut draft).unwrap();
            assert!(matches!(plan.write(&pool).await.unwrap(), Outcome::Reload));
        }
        sqlx::query("UPDATE characters SET deletion_end=NULL")
            .execute(&pool)
            .await
            .unwrap();
        let mut app = app();
        app.insert_resource(DbPool::from(pool.clone()))
            .insert_resource(tasks.clone());
        let e = app.world_mut().spawn((fixture(), GoldPouch::new(497))).id();
        let mut state = SystemState::<(Store, Query<(&mut PlayerInventory, &GoldPouch)>)>::new(app.world_mut());
        let stored = || {
            sqlx::query_as::<_, (i64, i16, Option<i32>, i16, i64)>(
                "SELECT gold, slot, durability, upgrade_level, variance FROM characters JOIN character_items
             ON id=character_id ORDER BY slot",
            )
            .fetch_all(&pool)
        };

        // A failed final gold update rolls back both repairs. Retry after clearing the test constraint.
        for retry in [false, true] {
            if retry {
                sqlx::query("ALTER TABLE characters DROP CONSTRAINT characters_gold_check")
                    .execute(&pool)
                    .await
                    .unwrap();
            }
            let (mut store, mut players) = state.get_mut(app.world_mut()).unwrap();
            let (mut inv, gold) = players.get_mut(e).unwrap();
            let (draft, receipt) = quote(&inv, *gold);
            assert!(store.start(e, 1, 11, &mut inv, draft, receipt).is_ok());
            let (again, duplicate) = quote(&inv, *gold);
            assert!(store.start(e, 1, 11, &mut inv, again, duplicate).is_err());
            verify(&mut app, e, 497, [0, 60], 0);
            settle(&mut app).await;
            if !retry {
                verify(&mut app, e, 497, [0, 60], 0);
                assert_eq!(
                    stored().await.unwrap(),
                    [(497, 6, Some(0), 7, 42), (497, 17, Some(60), 7, 42)]
                );
            }
        }
        verify(&mut app, e, 0, [62, 62], 0);
        // NULL means full durability. The server reconstructs the rolled maximum of 62.
        assert_eq!(stored().await.unwrap(), [(0, 6, None, 7, 42), (0, 17, None, 7, 42)]);

        let (mut store, mut players) = state.get_mut(app.world_mut()).unwrap();
        let (mut inv, gold) = players.get_mut(e).unwrap();
        let mut sale = Draft::new(&inv, *gold);
        let reply = merchant::trade(
            &mut sale,
            2003,
            InventoryOperationRequest::SellItem {
                slot: 17,
                amount: 1,
                npc_unique_id: 42,
            },
            None,
        )
        .unwrap();
        assert!(store.start(e, 1, 11, &mut inv, sale, Receipt::Trade(reply)).is_ok());
        verify(&mut app, e, 0, [62, 62], 0);
        settle(&mut app).await;
        verify(&mut app, e, 21, [62, u32::MAX], 1);
        assert_eq!(stored().await.unwrap(), [(21, 6, None, 7, 42)]);

        let (mut store, mut players) = state.get_mut(app.world_mut()).unwrap();
        let (mut inv, gold) = players.get_mut(e).unwrap();
        let mut restore = Draft::new(&inv, *gold);
        let reply = merchant::buyback(&mut restore.inventory, &mut restore.gold, 0).unwrap();
        assert!(store
            .start(e, 1, 11, &mut inv, restore, Receipt::Restore(reply))
            .is_ok());
        verify(&mut app, e, 21, [62, u32::MAX], 1);
        // A disconnect snapshot sees the pre-buyback balance. It may save
        // location and HP but must not restore those 21 gold after settlement.
        let stale = crate::persistence::VitalSnapshot::new(
            &Position::new(
                silkroad_game_base::GlobalPosition(cgmath::Vector3::new(1000., 2., 300.)),
                silkroad_game_base::Heading(0.),
            ),
            &Health::new(83),
            &Mana::with_max(100),
            &GoldPouch::new(21),
        );
        app.world_mut().resource_scope(|world, mut vitals: Mut<VitalWrites>| {
            let mut writes = world.resource_mut::<ProgressionWrites>();
            vitals.enqueue(&mut writes, &tasks, &pool, 1, 11, stale);
        });
        // A queued reconnect must read the complete buyback, even if the original session vanished.
        app.world_mut().despawn(e);
        let db = pool.clone();
        let snapshot = app
            .world_mut()
            .resource_mut::<ProgressionWrites>()
            .enqueue(&tasks, 1, async move {
                sqlx::query_as::<_, (i64, Option<i32>, i16, i64)>(
                    "SELECT gold,durability,upgrade_level,variance FROM characters JOIN character_items
                 ON id=character_id WHERE slot=17",
                )
                .fetch_one(&db)
                .await
                .unwrap()
            });
        assert_eq!(snapshot.await.unwrap(), (0, None, 7, 42));
        assert_eq!(
            sqlx::query_as::<_, (i64, i32)>("SELECT gold,current_hp FROM characters")
                .fetch_one(&pool)
                .await
                .unwrap(),
            (0, 83)
        );
        settle(&mut app).await;
    });
}

#[test]
fn storage_gold_receipt_is_a_delta_and_must_conserve_both_balances() {
    let bag = fixture();
    let wallet = GoldPouch::new(1000);
    let chest = AccountChest::default();
    let deposit = InventoryOperationRequest::DepositGold { amount: 600 };
    let withdraw = InventoryOperationRequest::WithdrawGold { amount: 250 };
    assert!(Draft::storage_gold(&bag, wallet, &chest, withdraw).is_err());
    let (mut draft, receipt) = Draft::storage_gold(&bag, wallet, &chest, deposit).unwrap();
    assert!(matches!(
        receipt,
        Receipt::Trade(InventoryOperationResponseData::DepositGold { amount: 600 })
    ));
    assert_eq!((wallet.amount(), chest.gold(), draft.gold.amount()), (1000, 0, 400));
    draft.gold.gain(1);
    assert!(Commit::prepare(1, 11, &bag, &mut draft).is_none());
    assert!(Draft::storage_gold(&bag, wallet, &chest, InventoryOperationRequest::DropGold { amount: 1 }).is_err());
}

#[test]
#[ignore = "requires local Postgres, uses temporary tables only"]
fn storage_gold_transaction_and_reload() {
    use crate::game::chest::load_account_chest;
    let runtime = Arc::new(Runtime::new().unwrap());
    let tasks = TaskCreator::from(runtime.clone());
    runtime.block_on(async {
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
            "CREATE TEMP TABLE account_chest (
                 user_id int PRIMARY KEY, capacity smallint DEFAULT 150, gold bigint DEFAULT 0);
             CREATE TEMP TABLE account_chest_items (user_id int, slot smallint, item_obj_id int,
                  upgrade_level smallint, variance bigint, amount smallint, durability int, magic bigint[] DEFAULT '{}', advanced smallint DEFAULT 0, sockets bigint[] DEFAULT '{-1,-1,-1}');
             CREATE TEMP TABLE characters (
                 id int PRIMARY KEY, user_id int, deletion_end timestamp, gold bigint CHECK (gold <> 500));
             INSERT INTO characters VALUES (11, 1, NULL, 1000), (12, 1, NULL, 100), (13, 1, now(), 1000);",
        )
        .execute(&pool)
        .await
        .unwrap();
        let balances = || {
            sqlx::query_as::<_, (i64, i64, i16)>(
                "SELECT c.gold,a.gold,a.capacity FROM characters c
             JOIN account_chest a USING(user_id) WHERE c.id=11",
            )
            .fetch_one(&pool)
        };

        let deposit = InventoryOperationRequest::DepositGold { amount: 600 };
        let withdraw = InventoryOperationRequest::WithdrawGold { amount: 250 };
        let bag = fixture();
        let mut chest = AccountChest::default();
        let wallet = GoldPouch::new(1000);
        for (owner, id, before) in [(2, 11, 1000), (1, 99, 1000), (1, 13, 1000), (1, 11, 999)] {
            let (mut draft, _) = Draft::storage_gold(&bag, GoldPouch::new(before), &chest, deposit).unwrap();
            let plan = Commit::prepare(owner, id, &bag, &mut draft).unwrap();
            assert!(matches!(plan.write(&pool).await.unwrap(), Outcome::Reload));
        }
        let mut app = app();
        app.insert_resource(DbPool::from(pool.clone()))
            .insert_resource(tasks.clone());
        chest.set_open_npc(Some(Entity::PLACEHOLDER));
        let e = app.world_mut().spawn((bag, wallet, chest)).id();
        let mut systems =
            SystemState::<(Store, Query<(&mut PlayerInventory, &GoldPouch, &mut AccountChest)>)>::new(app.world_mut());
        // First force a wallet error after creating and crediting the account row.
        for amount in [500, 600] {
            let (mut store, mut players) = systems.get_mut(app.world_mut()).unwrap();
            let (mut bag, gold, mut chest) = players.get_mut(e).unwrap();
            let request = InventoryOperationRequest::DepositGold { amount };
            let make = |bag: &PlayerInventory| Draft::storage_gold(bag, *gold, &chest, request).unwrap();
            let (draft, receipt) = make(&bag);
            assert!(store.start(e, 1, 11, &mut bag, draft, receipt).is_ok());
            let (draft, receipt) = make(&bag);
            assert!(store.start(e, 1, 11, &mut bag, draft, receipt).is_err());
            assert_eq!((gold.amount(), chest.gold()), (1000, 0));
            if amount == 600 {
                chest.set_open_npc(None);
            }
            settle(&mut app).await;
            let chest = app.world().get::<AccountChest>(e).unwrap();
            let gold = app.world().get::<GoldPouch>(e).unwrap().amount();
            assert!(!app.world().get::<PlayerInventory>(e).unwrap().busy());
            if amount == 500 {
                assert_eq!((gold, chest.gold()), (1000, 0));
                assert_eq!(
                    sqlx::query_scalar::<_, i64>("SELECT count(*) FROM account_chest")
                        .fetch_one(&pool)
                        .await
                        .unwrap(),
                    0
                );
            } else {
                assert_eq!((gold, chest.gold(), chest.open_npc()), (400, 600, None));
                assert_eq!(balances().await.unwrap(), (400, 600, 150));
            }
        }
        // Another character observed the same 600. Its cached withdrawal
        // must fail even though that character's own wallet still matches.
        sqlx::query("UPDATE account_chest SET capacity=210")
            .execute(&pool)
            .await
            .unwrap();
        let (mut store, mut players) = systems.get_mut(app.world_mut()).unwrap();
        let (mut bag, gold, chest) = players.get_mut(e).unwrap();
        let (mut other, _) = Draft::storage_gold(&bag, GoldPouch::new(100), &chest, withdraw).unwrap();
        let stale = Commit::prepare(1, 12, &bag, &mut other).unwrap();
        let (draft, receipt) = Draft::storage_gold(&bag, *gold, &chest, withdraw).unwrap();
        assert!(matches!(
            receipt,
            Receipt::Trade(InventoryOperationResponseData::WithdrawGold { amount: 250 })
        ));
        assert!(store.start(e, 1, 11, &mut bag, draft, receipt).is_ok());
        app.world_mut().despawn(e);
        let db = pool.clone();
        let snapshot = app
            .world_mut()
            .resource_mut::<ProgressionWrites>()
            .enqueue(&tasks, 1, async move { load_account_chest(&db, 1).await.unwrap().gold });
        assert_eq!(snapshot.await.unwrap(), 350);
        settle(&mut app).await;
        assert!(matches!(stale.write(&pool).await.unwrap(), Outcome::Reload));
        assert_eq!(balances().await.unwrap(), (650, 350, 210));
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT gold FROM characters WHERE id=12")
                .fetch_one(&pool)
                .await
                .unwrap(),
            100
        );
    });
}

#[test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL and SILKROAD_MEDIA_PK2, temporary tables only"]
fn berserk_refill_commits_gauge_and_stack_together() -> Result<(), sqlx::Error> {
    use silkroad_protocol::world::CharacterPointsUpdate;
    use skrillax_server::Connection;

    let items = crate::world::packed_test_items();
    let mut inv = PlayerInventory::for_test(49);
    let slot = inv.slot_from_raw(17).unwrap();
    let request = ItemUseRequest { slot: 17, type_id: [0x31, 12, 1, 8], extra: vec![] };
    let gold = GoldPouch::new(123);
    let family = u32::from_le_bytes(BERSERK_REFILL_TYPE);
    let plan = |bag: &PlayerInventory, req: &ItemUseRequest, points| {
        Draft::berserk_refill(bag, gold, req, 110, points, 77, (family, 1000))
    };
    for id in [5921, 10485, 41709, 23274, 23441, 24336, 32897, 40377, 40378, 41617, 24778] {
        inv.set_item(slot, Item {
            magic: [0; 11], advanced: 0, sockets: [-1; 3], reference: items.find_id(id).unwrap(),
            variance: None, type_data: ItemTypeData::Consumable { amount: if id == 24778 { 2 } else { 1 } },
        }).unwrap();
        assert_eq!(plan(&inv, &request, 2).is_ok(), !matches!(id, 5921 | 10485 | 41709), "item {id}");
    }
    assert!(plan(&inv, &request, 5).is_err());
    for bad in [
        ItemUseRequest { slot: 6, ..request.clone() },
        ItemUseRequest { type_id: [0x30, 12, 1, 1], ..request.clone() },
        ItemUseRequest { extra: vec![1], ..request.clone() },
    ] {
        assert!(plan(&inv, &bad, 2).is_err());
    }
    let runtime = Arc::new(Runtime::new().unwrap());
    runtime.block_on(async {
        let pool = merchant_test_pool().await?;
        sqlx::raw_sql(
            "ALTER TABLE pg_temp.characters ADD COLUMN berserk_points SMALLINT NOT NULL DEFAULT 2;
             INSERT INTO characters (id,user_id,gold) VALUES (11,1,123);
             INSERT INTO character_items (character_id,slot,item_obj_id,amount,upgrade_level) VALUES (11,17,24778,2,0);
             ALTER TABLE pg_temp.character_items ADD CONSTRAINT reject_dose CHECK (amount <> 1)",
        ).execute(&pool).await?;
        let _ = inv.changes();
        let (mut stale, _) = plan(&inv, &request, 1).unwrap();
        let commit = Commit::prepare(1, 11, &inv, &mut stale).unwrap();
        assert!(matches!(commit.write(&pool).await?, Outcome::Reload));
        let mut app = app();
        app.insert_resource(DbPool::from(pool.clone())).insert_resource(TaskCreator::from(runtime.clone()));
        let (connection, peer) = Connection::detached();
        let mut player = repair_player();
        player.character.berserk_points = 2;
        let e = app.world_mut().spawn((inv, gold, player, Client(connection))).id();
        let mut systems = SystemState::<(Store, Query<&mut PlayerInventory>)>::new(app.world_mut());
        for retry in [false, true] {
            if retry {
                sqlx::query("ALTER TABLE pg_temp.character_items DROP CONSTRAINT reject_dose").execute(&pool).await?;
            }
            let (mut store, mut players) = systems.get_mut(app.world_mut()).unwrap();
            let mut bag = players.get_mut(e).unwrap();
            for first in [true, false] {
                let (draft, receipt) = plan(&bag, &request, 2).unwrap();
                assert_eq!(store.start(e, 1, 11, &mut bag, draft, receipt).is_ok(), first);
            }
            assert!(app.world().resource::<Pending>().refilling(e));
            assert!(peer.sent().is_none());
            settle(&mut app).await;
            let bag = app.world().get::<PlayerInventory>(e).unwrap();
            let player = app.world().get::<Player>(e).unwrap();
            let (points, count) = if retry { (5, 1) } else { (2, 2) };
            assert_eq!(player.character.berserk_points, points);
            assert_eq!(player.timers.items.contains_key(&family), retry);
            assert_eq!(bag.get_item_at(slot).unwrap().stack_size(), count);
            assert!(!bag.busy());
            let stored = sqlx::query_as::<_, (i16, i16)>(
                "SELECT berserk_points,amount FROM characters JOIN character_items ON character_id=id WHERE id=11 AND slot=17",
            ).fetch_one(&pool).await?;
            assert_eq!(stored, (i16::from(points), count as i16));
            let packet = peer.sent().unwrap();
            let reply = packet.as_packet::<ItemUseResponse>().unwrap();
            if retry {
                assert_eq!(*reply, ItemUseResponse::Success { slot: 17, remaining_amount: 1, type_id: request.type_id });
                assert!(matches!(peer.sent().unwrap().as_packet::<CharacterPointsUpdate>(),
                    Some(CharacterPointsUpdate::Berserk { amount: 5, source: 77 })));
            } else {
                assert!(matches!(reply, ItemUseResponse::Failure { .. }));
            }
            assert!(peer.sent().is_none());
        }
        // The energy of life lends one such potion. Nothing leaves the bag, and a second one is never given.
        use crate::game::boosters::{Boosters, Reply};
        use silkroad_protocol::boosters::UseLentItemResponse;
        let until = current_unix_ms() + 3_600_000;
        sqlx::raw_sql(&format!(
            "CREATE TEMP TABLE character_boosters(character_id int, kind smallint, refills smallint, expires_at_ms bigint);
             INSERT INTO character_boosters VALUES (11, 3, 1, {until});
             UPDATE characters SET berserk_points = 1 WHERE id = 11",
        )).execute(&pool).await?;
        app.world_mut().entity_mut(e).insert(Boosters::energy_for_test(until));
        for (left, points) in [(true, 5), (false, 1)] {
            app.world_mut().get_mut::<Player>(e).unwrap().character.berserk_points = 1;
            sqlx::query("UPDATE characters SET berserk_points = 1 WHERE id = 11").execute(&pool).await?;
            let (mut store, mut players) = systems.get_mut(app.world_mut()).unwrap();
            let mut bag = players.get_mut(e).unwrap();
            let mut draft = Draft::new(&bag, gold);
            draft.progress = Some(Progress::Berserk { from: 1, lent: true });
            let receipt = Receipt::Scroll(Reply::Refill { package: 23448, source: 77 });
            assert!(store.start(e, 1, 11, &mut bag, draft, receipt).is_ok());
            assert!(app.world().resource::<Pending>().refilling(e));
            if left {
                settle(&mut app).await;
            } else {
                // The server believed in a potion that the database does not have. The player has to load again.
                tokio::time::timeout(Duration::from_secs(5), async {
                    while !app.world().resource::<Pending>().0[0].discarding {
                        app.update();
                        tokio::time::sleep(Duration::from_millis(2)).await;
                    }
                })
                .await
                .unwrap();
                assert!(app.world().get::<PlayerInventory>(e).unwrap().busy());
                assert_eq!(app.world().resource::<Messages<ClientDisconnectedEvent>>().len(), 1);
            }
            let stored: (i16, i16, i16) = sqlx::query_as(
                "SELECT berserk_points, amount, refills FROM characters JOIN character_items i ON i.character_id=id
                 JOIN character_boosters b ON b.character_id=id WHERE id=11 AND slot=17",
            ).fetch_one(&pool).await?;
            assert_eq!(stored, (points, 1, 0));
            let reply = peer.sent().and_then(|packet| packet.as_packet::<UseLentItemResponse>().copied());
            if left {
                assert_eq!(reply, Some(UseLentItemResponse::Success { package: 23448, item: 23441 }));
                assert!(matches!(peer.sent().unwrap().as_packet::<CharacterPointsUpdate>(),
                    Some(CharacterPointsUpdate::Berserk { amount: 5, source: 77 })));
                assert_eq!(app.world().get::<Player>(e).unwrap().character.berserk_points, 5);
            } else {
                assert!(reply.is_none());
                assert_eq!(app.world().get::<Player>(e).unwrap().character.berserk_points, 1);
            }
        }
        Ok(())
    })
}

#[tokio::test]
#[ignore = "local Media and SILKROAD_TEST_DATABASE_URL, temporary tables only"]
async fn mall_expansion_packed() -> Result<(), sqlx::Error> {
    let items = crate::world::packed_test_items();
    let pool = merchant_test_pool().await?;
    sqlx::raw_sql("CREATE TEMP TABLE account_chest (user_id int PRIMARY KEY, capacity smallint);
        INSERT INTO account_chest VALUES (5,150);
        INSERT INTO characters VALUES (1,5,NULL,0),(2,5,NULL,0);").execute(&pool).await?;
    sqlx::raw_sql(include_str!("../../../migrations/20261231172000_mall_capacity.sql"))
        .execute(&pool).await?;
    let mut chest = AccountChest::default();
    for (character, id, succeeds) in [
        (1, 35259, true), (1, 24405, false), (2, 24405, true),
        (1, 24406, true), (2, 35260, true), (1, 35260, false),
    ] {
        let reference = items.find_id(id).unwrap();
        let expansion = Expansion::for_code(reference.code()).unwrap();
        // Use an old snapshot for the duplicate, so the DB guard is also exercised.
        let mut inv = PlayerInventory::for_test(59);
        let slot = inv.slot_from_raw(44).unwrap();
        inv.put_item_at(slot, Item {
            magic: [0; 11], advanced: 0, sockets: [-1; 3], reference, variance: None,
            type_data: ItemTypeData::Consumable { amount: 1 },
        }).unwrap();
        sqlx::query("DELETE FROM character_items").execute(&pool).await?;
        crate::comp::inventory::save_inventory(&pool, character, &inv.changes(), None).await?;
        let mut req = ItemUseRequest {
            slot: 44 | 0x80, type_id: reference.common.type_id.to_packed_le_bytes(), extra: vec![1],
        };
        let plan = |r: &ItemUseRequest| expansion.plan(&inv, GoldPouch::new(0), Some(&chest), r, 110, (0, 1000));
        assert!(plan(&req).is_err());
        req.extra.clear();
        req.type_id[3] ^= 1;
        assert!(plan(&req).is_err());
        req.type_id[3] ^= 1;
        req.type_id[0] |= 1;
        let (mut draft, receipt) = plan(&req).unwrap();
        let Receipt::Expansion { used, update, .. } = receipt else { panic!() };
        assert!(matches!(used, ItemUseResponse::Success { slot: 44, remaining_amount: 0, .. }));
        let commit = Commit::prepare(5, character, &inv, &mut draft).unwrap();
        assert!(inv.get_item_at(slot).is_some());
        assert_eq!(inv.size(), 59);
        assert_eq!(matches!(commit.write(&pool).await?, Outcome::Saved), succeeds);
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM character_items").fetch_one(&pool).await?;
        assert_eq!(count, i64::from(!succeeds));
        if !succeeds { continue; }
        assert!(matches!(commit.write(&pool).await?, Outcome::Reload));
        if expansion == Expansion::Bag {
            assert_eq!((update.storage_kind, update.new_capacity), (1, 91));
            assert!(draft.inventory.slot_from_raw(90).is_ok());
            assert!(draft.inventory.slot_from_raw(91).is_err());
            let expanded: bool = sqlx::query_scalar("SELECT mall_bag_expanded FROM characters WHERE id=$1")
                .bind(character as i32).fetch_one(&pool).await?;
            use silkroad_agent_persistence::{StoredQuest, QuestState};
            let journal = [StoredQuest::new(220, QuestState::Completed)];
            assert_eq!(crate::game::quest::unlocked_capacity(&journal, expanded), 91);
        } else {
            let expected = chest.expand_capacity(30).unwrap();
            assert_eq!((update.storage_kind, update.new_capacity), (2, expected));
        }
    }
    let state: (i16, i16) = sqlx::query_as("SELECT capacity,mall_expansions FROM account_chest")
        .fetch_one(&pool).await?;
    assert_eq!(state, (210, 2));
    Ok(())
}

fn repair_player() -> Player {
    use silkroad_game_base::{Character, Race, SpawningState, Stats};
    Player {
        preferences: crate::game::social::Preferences::new(0),
        timers: default(),
        user: silkroad_agent_persistence::ServerUser {
            id: 1,
            username: "fixture".into(),
            permissions: default(),
            job: 0,
            premium_type: 0,
            premium_end: None,
        },
        character: Character {
            id: 11,
            name: "Fixture".into(),
            race: Race::Chinese,
            scale: 0,
            level: 110,
            max_level: 110,
            exp: 0,
            sp: 0,
            sp_exp: 0,
            stats: Stats::new(20, 20),
            stat_points: 0,
            current_hp: 100,
            current_mp: 100,
            berserk_points: 0,
            gold: 123,
            beginner_mark: false,
            gm: false,
            state: SpawningState::Finished,
            masteries: vec![],
            skills: vec![],
        },
        return_teleport_id: None,
        reverse: default(),
    }
}

#[test]
#[ignore = "requires local Media and SILKROAD_TEST_DATABASE_URL, temporary tables only"]
fn portable_repair_packed_transaction() -> Result<(), sqlx::Error> {
    let items = crate::world::packed_test_items();
    let hammer = items.find_id(3784).unwrap();
    assert!(hammer.is_repair_hammer());
    let mut inv = PlayerInventory::for_test(49);
    let req = ItemUseRequest {
        slot: 0x91,
        type_id: REPAIR_HAMMER_TYPE,
        extra: vec![],
    };
    let (family, ms, _) = silkroad_data::itemdata::reuse(req.type_id, hammer.params, false);
    let slot = inv.slot_from_raw(17).unwrap();
    inv.put_item_at(
        slot,
        Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference: hammer,
            variance: None,
            type_data: ItemTypeData::Consumable { amount: 1 },
        },
    )
    .unwrap();
    for (raw, wear) in [(6, 0), (18, 38)] {
        let target = inv.slot_from_raw(raw).unwrap();
        inv.put_item_at(
            target,
            Item {
                magic: [0; 11],
                advanced: 0,
                sockets: [-1; 3],
                reference: items.find_id(10775).unwrap(),
                variance: Some(95),
                type_data: ItemTypeData::Equipment {
                    upgrade_level: 3,
                    durability: Some(wear),
                },
            },
        )
        .unwrap();
    }
    let runtime = Arc::new(Runtime::new().unwrap());
    let tasks = TaskCreator::from(runtime.clone());
    runtime.block_on(async {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .after_connect(|conn, _| {
                Box::pin(async move {
                    sqlx::query("SET search_path=pg_temp,pg_catalog").execute(conn).await?;
                    Ok(())
                })
            })
            .connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap())
            .await?;
        sqlx::raw_sql(
            "CREATE TEMP TABLE characters (id int PRIMARY KEY,user_id int,deletion_end timestamp,gold bigint);
            INSERT INTO characters VALUES(11,1,NULL,123);
            CREATE TEMP TABLE character_items (
            character_id int, slot smallint, item_obj_id int, upgrade_level smallint,
            variance bigint, amount smallint, durability int, magic bigint[] DEFAULT '{}', advanced smallint DEFAULT 0, sockets bigint[] DEFAULT '{-1,-1,-1}', PRIMARY KEY(character_id, slot),
            CONSTRAINT fail_bag CHECK (slot <> 18 OR durability IS NOT NULL))",
        )
        .execute(&pool)
        .await?;
        crate::comp::inventory::save_inventory(&pool, 11, &inv.changes(), None).await?;
        let state = || {
            sqlx::query_as::<_, (i16, i16, Option<i32>)>(
                "SELECT slot,amount,durability FROM character_items ORDER BY slot",
            )
            .fetch_all(&pool)
        };
        let mut app = app();
        app.insert_resource(DbPool::from(pool.clone())).insert_resource(tasks);
        let e = app.world_mut().spawn((inv, GoldPouch::new(123), repair_player())).id();
        let mut systems = SystemState::<(Store, Query<(&mut PlayerInventory, &GoldPouch)>)>::new(app.world_mut());
        for retry in [false, true] {
            if retry {
                // Older console grants saved zero durability on consumables.
                sqlx::query("UPDATE pg_temp.character_items SET durability=0 WHERE slot=17")
                    .execute(&pool)
                    .await?;
                sqlx::query("ALTER TABLE pg_temp.character_items DROP CONSTRAINT fail_bag")
                    .execute(&pool)
                    .await?;
            }
            let (mut store, mut players) = systems.get_mut(app.world_mut()).unwrap();
            let (mut bag, gold) = players.get_mut(e).unwrap();
            let plan = |bag: &PlayerInventory| Draft::hammer(bag, *gold, &req, 110, family, ms).unwrap();
            let (draft, receipt) = plan(&bag);
            let Receipt::Hammer { used, updates, .. } = &receipt else {
                panic!()
            };
            assert_eq!(
                *used,
                ItemUseResponse::Success {
                    slot: 17,
                    remaining_amount: 0,
                    type_id: REPAIR_HAMMER_TYPE
                }
            );
            assert_eq!(
                updates.iter().map(|u| (u.slot, u.durability)).collect::<Vec<_>>(),
                [(6, 70), (18, 70)]
            );
            assert!(store.start(e, 1, 11, &mut bag, draft, receipt).is_ok());
            let (draft, receipt) = plan(&bag);
            assert!(store.start(e, 1, 11, &mut bag, draft, receipt).is_err());
            assert!(bag.busy() && bag.get_item_at(slot).is_some());
            assert_eq!(bag.weapon().unwrap().durability(), 0);
            assert!(app.world().get::<Player>(e).unwrap().timers.items.is_empty());
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs(3));
            settle(&mut app).await;
            let bag = app.world().get::<PlayerInventory>(e).unwrap();
            assert!(!bag.busy());
            let timer = app.world().get::<Player>(e).unwrap().timers.items.get(&family).copied();
            assert_eq!(app.world().get::<GoldPouch>(e).unwrap().amount(), 123);
            if retry {
                assert_eq!(timer, Some(Duration::from_secs(6) + Duration::from_millis(ms.into())));
                assert!(bag.get_item_at(slot).is_none());
                assert_eq!(bag.weapon().unwrap().durability(), 70);
                assert_eq!(state().await?, [(6, 1, None), (18, 1, None)]);
                assert!(matches!(
                    Draft::hammer(bag, GoldPouch::new(123), &req, 110, family, ms),
                    Err(INVALID_ITEM)
                ));
            } else {
                assert_eq!(timer, None);
                assert!(bag.get_item_at(slot).is_some());
                assert_eq!(bag.weapon().unwrap().durability(), 0);
                assert_eq!(state().await?, [(6, 1, Some(0)), (17, 1, None), (18, 1, Some(38))]);
            }
            assert!(app
                .world_mut()
                .get_mut::<PlayerInventory>(e)
                .unwrap()
                .changes()
                .is_empty());
        }
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT gold FROM characters")
                .fetch_one(&pool)
                .await?,
            123
        );
        Ok(())
    })
}

#[tokio::test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL, temporary tables only"]
async fn fixed_package_payment_and_destinations_persist_together() -> Result<(), sqlx::Error> {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .after_connect(|conn, _| {
            Box::pin(async move {
                sqlx::query("SET search_path=pg_temp,pg_catalog").execute(conn).await?;
                Ok(())
            })
        })
        .connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap())
        .await?;
    sqlx::raw_sql("CREATE TEMP TABLE characters(id int PRIMARY KEY, user_id int, deletion_end timestamp, gold bigint CHECK(gold >= 50));
        CREATE TEMP TABLE character_items (
            character_id int, slot smallint, item_obj_id int, upgrade_level smallint DEFAULT 0,
            variance bigint, amount smallint, durability int, magic bigint[] DEFAULT '{}', advanced smallint DEFAULT 0, sockets bigint[] DEFAULT '{-1,-1,-1}', PRIMARY KEY(character_id, slot));
        INSERT INTO characters VALUES(1,5,NULL,100);
        INSERT INTO character_items(character_id, slot, item_obj_id, amount) VALUES(1,17,2,6),(1,18,3,4),(1,19,7,1)")
        .execute(&pool).await?;
    let (inv, mut draft) = merchant::tests::fixed_package_payment();
    let commit = Commit::prepare(5, 1, &inv, &mut draft).unwrap();
    let state = || {
        sqlx::query_as::<_, (i64, i16, i32, i16)>(
            "SELECT gold, slot, item_obj_id, amount FROM pg_temp.characters
         JOIN pg_temp.character_items ON character_id=id ORDER BY slot",
        )
        .fetch_all(&pool)
    };
    // The last cell was occupied after quoting. Never replace that item.
    assert!(matches!(commit.write(&pool).await?, Outcome::Reload));
    assert_eq!(state().await?, [(100, 17, 2, 6), (100, 18, 3, 4), (100, 19, 7, 1)]);
    sqlx::query("DELETE FROM character_items WHERE slot=19")
        .execute(&pool)
        .await?;
    // Force the final wallet update to fail after all item writes.
    assert!(commit.write(&pool).await.is_err());
    assert_eq!(state().await?, [(100, 17, 2, 6), (100, 18, 3, 4)]);
    sqlx::query("ALTER TABLE pg_temp.characters DROP CONSTRAINT characters_gold_check")
        .execute(&pool)
        .await?;
    assert!(matches!(commit.write(&pool).await?, Outcome::Saved));
    assert!(matches!(commit.write(&pool).await?, Outcome::Reload));
    assert_eq!(state().await?, [(40, 17, 1, 100), (40, 18, 3, 2), (40, 19, 1, 100)]);
    Ok(())
}

#[test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL and SILKROAD_MEDIA_PK2, temporary tables only"]
fn devil_extension_commits_both_items_or_neither() {
    use crate::game::devil;
    Runtime::new().unwrap().block_on(async {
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
            "CREATE TEMP TABLE characters (id int PRIMARY KEY, user_id int, deletion_end timestamp, gold bigint);
             CREATE TEMP TABLE character_items (
                character_id int, slot smallint, item_obj_id int, upgrade_level smallint,
                variance bigint, amount smallint, durability int, magic bigint[] DEFAULT '{}', advanced smallint DEFAULT 0, sockets bigint[] DEFAULT '{-1,-1,-1}', PRIMARY KEY(character_id, slot));
             INSERT INTO characters VALUES (11, 7, NULL, 1000);
             INSERT INTO character_items VALUES
                (11,17,24391,0,NULL,1,NULL), (11,18,24395,0,NULL,1,NULL)",
        )
        .execute(&pool)
        .await
        .unwrap();
        let mut bag = PlayerInventory::for_test(32);
        for (slot, item) in devil::tests::setup().items() {
            bag.set_item(slot, *item).unwrap();
        }
        let mut draft = Draft::new(&bag, GoldPouch::new(1000));
        let awake = ItemUseRequest { slot: 17, type_id: [0x30, 4, 14, 1], extra: vec![] };
        let extend = ItemUseRequest { slot: 18, type_id: [0x30, 12, 13, 16], extra: vec![17] };
        let now = chrono::Utc::now().timestamp() as u64;
        devil::use_item(&mut draft.inventory, &awake, 110, now).unwrap();
        let commit = Commit::prepare(7, 11, &bag, &mut draft).unwrap();
        assert!(matches!(commit.write(&pool).await.unwrap(), Outcome::Saved));
        bag.accept_merchant(draft.inventory);
        let state = || sqlx::query_as::<_, (i16, Option<i64>)>(
            "SELECT slot, variance FROM pg_temp.character_items ORDER BY slot"
        ).fetch_all(&pool);
        let before = state().await.unwrap();
        assert_eq!(before.len(), 2);
        let mut draft = Draft::new(&bag, GoldPouch::new(1000));
        devil::use_item(&mut draft.inventory, &extend, 110, now).unwrap();
        let commit = Commit::prepare(7, 11, &bag, &mut draft).unwrap();
        sqlx::query("ALTER TABLE pg_temp.character_items ADD CONSTRAINT fail_renew CHECK(slot <> 17) NOT VALID")
            .execute(&pool).await.unwrap();
        assert!(commit.write(&pool).await.is_err());
        assert_eq!(state().await.unwrap(), before);
        sqlx::query("ALTER TABLE pg_temp.character_items DROP CONSTRAINT fail_renew").execute(&pool).await.unwrap();
        assert!(matches!(commit.write(&pool).await.unwrap(), Outcome::Saved));
        assert_eq!(state().await.unwrap(), [(17, Some(before[0].1.unwrap() + 2_419_200))]);
        assert!(matches!(commit.write(&pool).await.unwrap(), Outcome::Reload));
    });
}

#[tokio::test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL and SILKROAD_MEDIA_PK2, temporary tables only"]
async fn spirit_boost_spends_the_scroll_and_raises_the_spirit_together() -> Result<(), sqlx::Error> {
    use crate::game::devil;
    let pool = merchant_test_pool().await?;
    let now = chrono::Utc::now().timestamp() as u64;
    let mut bag = PlayerInventory::for_test(32);
    for (slot, item) in devil::tests::setup().items() {
        bag.set_item(slot, *item).unwrap();
    }
    let mut scroll = *bag.get_item_at(bag.slot_from_raw(18).unwrap()).unwrap();
    scroll.reference = crate::world::packed_test_items().find_id(39738).unwrap();
    let cell = bag.slot_from_raw(18).unwrap();
    bag.set_item(cell, scroll).unwrap();
    let awake = ItemUseRequest { slot: 17, type_id: [0x30, 4, 14, 1], extra: vec![] };
    let mut draft = Draft::new(&bag, GoldPouch::new(1000));
    devil::use_item(&mut draft.inventory, &awake, 110, now).unwrap();
    bag.accept_merchant(draft.inventory);
    let variance = bag.get_item_at(bag.slot_from_raw(17).unwrap()).unwrap().variance.unwrap() as i64;
    sqlx::raw_sql("INSERT INTO characters VALUES (11, 7, NULL, 1000)").execute(&pool).await?;
    sqlx::query(
        "INSERT INTO character_items (character_id, slot, item_obj_id, upgrade_level, variance, amount)
         VALUES (11,17,24391,0,$1,1), (11,18,39738,0,NULL,1)",
    )
    .bind(variance)
    .execute(&pool)
    .await?;
    sqlx::raw_sql("ALTER TABLE character_items ADD CONSTRAINT fail_boost CHECK(slot <> 17) NOT VALID")
        .execute(&pool)
        .await?;

    let mut draft = Draft::new(&bag, GoldPouch::new(1000));
    let boost = ItemUseRequest { slot: 18, type_id: [0x30, 12, 3, 17], extra: vec![17] };
    devil::boost::use_scroll(&mut draft.inventory, &boost, 110, now, |_| 6).unwrap();
    let commit = Commit::prepare(7, 11, &bag, &mut draft).unwrap();
    let state = || {
        sqlx::query_as::<_, (i16, Option<i16>, Vec<i64>)>(
            "SELECT slot, upgrade_level, sockets FROM pg_temp.character_items ORDER BY slot",
        )
        .fetch_all(&pool)
    };
    assert!(commit.write(&pool).await.is_err());
    let untouched = |slot| (slot, Some(0), vec![-1; 3]);
    assert_eq!(state().await?, [untouched(17), untouched(18)]);
    sqlx::query("ALTER TABLE character_items DROP CONSTRAINT fail_boost").execute(&pool).await?;
    assert!(matches!(commit.write(&pool).await?, Outcome::Saved));
    // The scroll is gone. The levels and their end stay with the spirit for the next sign-in.
    let word = -((6 << 32) | (now as i64 + 10_800));
    assert_eq!(state().await?, [(17, Some(0), vec![word, -1, -1])]);
    assert!(matches!(commit.write(&pool).await?, Outcome::Reload));
    Ok(())
}

#[test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL and SILKROAD_MEDIA_PK2, temporary tables only"]
fn undressing_stores_both_pieces_or_neither_and_blocks_a_second_request() {
    use crate::game::{avatars, equipment::Wearer};
    use silkroad_agent_persistence::CharacterWorldItem;

    let runtime = Arc::new(Runtime::new().unwrap());
    let tasks = TaskCreator::from(runtime.clone());
    runtime.block_on(async {
        let pool = merchant_test_pool().await.unwrap();
        sqlx::raw_sql(
            "INSERT INTO characters VALUES (11, 7, NULL, 1000);
             INSERT INTO character_items (character_id, slot, item_obj_id, upgrade_level, amount, magic) VALUES
                (11,14,23293,0,1,'{4294967542}'), (11,15,24154,0,1,'{21474836728}'), (11,253,10144,0,1,'{}');
             ALTER TABLE character_items ADD CONSTRAINT reject_attachment CHECK (slot <> 18)",
        )
        .execute(&pool)
        .await
        .unwrap();
        crate::world::packed_test_items();
        let mut bag = PlayerInventory::for_test(19);
        for (raw, id, magic) in [(14, 23293, 4294967542), (15, 24154, 21474836728), (253, 10144, 0)] {
            let item = CharacterWorldItem {
                slot: raw, reference_id: id, amount: 1, variance: None, upgrade_level: 0, durability: None,
                magic: std::array::from_fn(|i| if i == 0 { magic } else { 0 }), advanced: 0, sockets: [-1; 3],
            };
            let reference = crate::world::packed_test_items().find_id(id).unwrap();
            let item = PlayerInventory::stored_item(reference, &item).unwrap();
            bag.set_item(MainInventorySlot::from_raw(raw).unwrap(), item).unwrap();
        }
        let plan = |bag: &PlayerInventory| {
            let mut draft = Draft::new(bag, GoldPouch::new(1000));
            let who = Wearer::from_model(40, silkroad_game_base::Race::Chinese, "CHAR_CH_MAN_TEST", None);
            let reply = avatars::change(&mut draft.inventory, who, 17, 1, false).unwrap();
            (draft, Receipt::Trade(reply))
        };
        let mut app = app();
        app.insert_resource(DbPool::from(pool.clone())).insert_resource(tasks);
        let e = app.world_mut().spawn((bag, GoldPouch::new(1000))).id();
        let mut state = SystemState::<(Store, Query<&mut PlayerInventory>)>::new(app.world_mut());
        for stored in [false, true] {
            if stored {
                sqlx::query("ALTER TABLE character_items DROP CONSTRAINT reject_attachment").execute(&pool).await.unwrap();
            }
            let (mut store, mut players) = state.get_mut(app.world_mut()).unwrap();
            let mut live = players.get_mut(e).unwrap();
            let (first, second) = (plan(&live), plan(&live));
            assert!(store.start(e, 7, 11, &mut live, first.0, first.1).is_ok());
            // The same request again in the same tick.
            assert!(live.busy());
            assert!(store.start(e, 7, 11, &mut live, second.0, second.1).is_err());
            settle(&mut app).await;
            let rows = sqlx::query_as::<_, (i16, i32, Vec<i64>)>(
                "SELECT slot, item_obj_id, magic FROM character_items ORDER BY slot",
            )
            .fetch_all(&pool)
            .await
            .unwrap();
            let slots = if stored { [17, 18, 253] } else { [14, 15, 253] };
            let expected = [(23293, vec![4294967542]), (24154, vec![21474836728]), (10144, vec![])];
            assert_eq!(rows, std::array::from_fn::<_, 3, _>(|i| (slots[i], expected[i].0, expected[i].1.clone())));
            let live = app.world().get::<PlayerInventory>(e).unwrap();
            assert!(!live.busy());
            for (slot, id, _) in rows {
                let item = live.get_item_at(MainInventorySlot::from_raw(slot as u8).unwrap()).unwrap();
                assert_eq!(item.reference.common.ref_id, id as u32);
            }
            assert_eq!(live.items().count(), 3);
        }
    });
}

#[test]
fn repair_rejection_keeps_the_native_reply_and_only_reports_insufficient_gold() {
    use silkroad_protocol::chat::{ChatSource, ChatUpdate};
    use skrillax_server::Connection;

    let (connection, peer) = Connection::detached();
    let client = Client(connection);
    for code in [0x03, 0x181e, 0x180f, 0x180f] {
        reject_repair(&client, code);
        assert!(matches!(
            peer.sent().unwrap().as_packet::<ItemRepairResponse>(),
            Some(ItemRepairResponse::Failure { error_code }) if *error_code == code
        ));
        if code == 0x180f {
            let packet = peer.sent().expect("missing gold notice");
            let notice = packet.as_packet::<ChatUpdate>().unwrap();
            assert!(matches!(notice.source, ChatSource::Notice));
            assert_eq!(notice.message, "Not enough gold to repair your equipment.");
        }
        assert!(peer.sent().is_none());
    }
}


#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2 and SILKROAD_TEST_DATABASE_URL, temporary tables only"]
fn magic_pop_machine_to_guide() {
    use crate::comp::npc::{NpcMenu, NPC};
    use silkroad_game_base::{GlobalPosition, Heading};
    use silkroad_protocol::magic_pop::*;
    use skrillax_server::Connection;

    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(),
        crate::world::BLOWFISH_KEY,
    ).unwrap();
    WorldData::load_data_from(&media).unwrap();
    let runtime = Arc::new(Runtime::new().unwrap());
    let tasks = TaskCreator::from(runtime.clone());
    runtime.block_on(async {
        let pool = merchant_test_pool().await.unwrap();
        sqlx::query("INSERT INTO characters VALUES(1,1,NULL,0)").execute(&pool).await.unwrap();
        let mut app = app();
        app.init_resource::<EntityLookup>()
            .insert_resource(tasks)
            .insert_resource(DbPool::from(pool.clone()))
            .add_message::<PlayerInputEvent<MagicPopOpenRequest>>()
            .add_message::<PlayerInputEvent<MagicPopPlayRequest>>()
            .add_systems(Update, crate::game::magic_pop::handle_magic_pop_play.after(finish));
        let at = |x| Position::new(GlobalPosition::from_ingame_position(x, 0., 1079.), Heading::from(0u16));
        for (unique_id, ref_id, x) in [(100, 9251, 6497.), (101, 9252, 6433.)] {
            let npc = NPC {
                raw_heading: 0, menu: NpcMenu::Special, travel: None,
                option_mask: WorldData::compute_npc_option_mask(false, WorldData::character_code(ref_id).unwrap()),
            };
            let e = app.world_mut().spawn((GameEntity { unique_id, ref_id }, npc, at(x))).id();
            app.world_mut().resource_mut::<EntityLookup>().add_entity(unique_id, e);
        }
        let (conn, peer) = Connection::detached();
        let mut bag = PlayerInventory::for_test(18);
        let slot = bag.slot_from_raw(17).unwrap();
        bag.put_item_at(slot, Item {
            reference: WorldData::items().find_id(9238).unwrap(),
            type_data: ItemTypeData::Consumable { amount: 1 },
            variance: None, magic: [0; 11], advanced: 0, sockets: [-1; 3],
        }).unwrap();
        crate::comp::inventory::save_inventory(&pool, 1, &bag.changes(), None).await.unwrap();
        let e = app.world_mut().spawn((
            bag, GoldPouch::new(0), Player::for_test("visitor"), Client(conn),
            at(6200.), Leveled::new(50, 50), Health::new(100),
        )).id();
        let play = MagicPopPlayRequest { npc_unique_id: 100, selection_id: 3847, card_slot: 17, card_kind: 0 };
        app.world_mut().write_message(PlayerInputEvent::new(e, play));
        app.update();
        assert!(matches!(peer.sent().unwrap().as_packet::<MagicPopPlayResponse>(), Some(MagicPopPlayResponse::Failure { .. })));
        app.world_mut().entity_mut(e).insert(at(6497.));
        app.world_mut().write_message(PlayerInputEvent::new(e, play));
        app.update();
        settle(&mut app).await;
        let answer = peer.sent().unwrap();
        let Some(MagicPopPlayResponse::Success { win_result }) = answer.as_packet::<MagicPopPlayResponse>() else {
            panic!("the machine needs B118 while its registered card still exists");
        };
        assert!(matches!(peer.sent().unwrap().as_packet::<InventoryOperationResult>(),
            Some(InventoryOperationResult::Success(InventoryOperationResponseData::RemovedByServer { slot: 17, .. }))));
        assert!(matches!(peer.sent().unwrap().as_packet::<InventoryOperationResult>(),
            Some(InventoryOperationResult::Success(InventoryOperationResponseData::PickupItem(_)))));
        let (coupon, receipt): (i32, i64) = sqlx::query_as("SELECT item_obj_id, variance FROM character_items WHERE slot=17")
            .fetch_one(&pool).await.unwrap();
        assert_eq!(coupon, if *win_result == 1 { 9239 } else { 9240 });
        app.world_mut().entity_mut(e).insert(at(6433.));
        let exchange = MagicPopOpenRequest { npc_unique_id: 101 };
        for first in [true, false] {
            app.world_mut().write_message(PlayerInputEvent::new(e, exchange));
            app.update();
            settle(&mut app).await;
            if first {
                for _ in 0..2 {
                    assert!(peer.sent().unwrap().as_packet::<InventoryOperationResult>().is_some());
                }
            }
            assert_eq!(peer.sent().unwrap().as_packet::<MagicPopOpenResponse>().unwrap().result, if first { 1 } else { 2 });
            let stored: Vec<i32> = sqlx::query_scalar("SELECT item_obj_id FROM character_items").fetch_all(&pool).await.unwrap();
            assert_eq!(stored, vec![receipt as i32]);
        }
    });
}
