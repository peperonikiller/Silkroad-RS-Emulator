use super::*;
use crate::game::chest::{apply_chest_slots, load_account_chest, ChestSlotDbOp};
use silkroad_game_base::ItemTypeData;
use silkroad_protocol::inventory::InventoryOperationRequest::{DepositItem, MoveChest, WithdrawItem};

const DEPOSIT: InventoryOperationRequest = DepositItem {
    inventory_slot: 17,
    chest_slot: 2,
    npc_unique_id: 1,
};
const MOVE: InventoryOperationRequest = MoveChest {
    source: 2,
    target: 63,
    amount: 1,
    npc_unique_id: 1,
};
const WITHDRAW: InventoryOperationRequest = WithdrawItem {
    chest_slot: 63,
    inventory_slot: 17,
    npc_unique_id: 1,
};

#[test]
fn full_personal_page_deposits_use_other_pages_without_swapping() {
    let bag = fixture();
    let slot = bag.slot_from_raw(17).unwrap();
    let mut chest = AccountChest::default();
    let request = DepositItem { inventory_slot: 17, chest_slot: 0, npc_unique_id: 1 };
    let deposit = |room: &AccountChest| Draft::storage_items(&bag, GoldPouch::new(0), room, request, 72);
    for i in 0..chest.capacity() {
        chest.add_item(weapon(30)).unwrap();
        if matches!(i, 28 | 29 | 30 | 59) {
            let (mut draft, reply) = deposit(&chest).unwrap();
            let expected = if i == 28 { 0 } else { i + 1 };
            assert!(matches!(reply, Receipt::Trade(InventoryOperationResponseData::DepositItem {
                inventory_slot: 17, chest_slot
            }) if chest_slot == expected));
            assert_eq!(draft.inventory.get_item_at(slot).is_some(), i == 28);
            let edit = draft.storage.take().unwrap();
            assert!(edit.matches(&chest));
            let mut changed = chest.clone();
            changed.add_item(weapon(31)).unwrap();
            assert_eq!(edit.matches(&changed), i == 28);
        }
    }
    assert!(matches!(deposit(&chest), Err(InventoryOperationError::InventoryFull)));
    assert!(bag.get_item_at(slot).is_some());
}

#[test]
fn storage_items_draft_keeps_live_state_and_checks_the_affected_cells() {
    let mut bag = fixture();
    let wallet = GoldPouch::new(0);
    let mut chest = AccountChest::default();
    let slot = bag.slot_from_raw(17).unwrap();
    let mut item = *bag.get_item_at(slot).unwrap();
    let mut def = item.reference.clone();
    def.storage_unit_price = 24;
    item.reference = Box::leak(Box::new(def));
    bag.set_item(slot, item).unwrap();
    assert!(matches!(
        Draft::storage_items(&bag, wallet, &chest, DEPOSIT, 73),
        Err(InventoryOperationError::NotEnoughGold)
    ));
    let (mut paid, _) = Draft::storage_items(&bag, GoldPouch::new(24), &chest, DEPOSIT, 73).unwrap();
    assert_eq!(paid.gold.amount(), 0);
    paid.gold.gain(1);
    assert!(Commit::prepare(7, 11, &bag, &mut paid).is_none());
    let (mut draft, reply) = Draft::storage_items(&bag, wallet, &chest, DEPOSIT, 72).unwrap();
    assert!(matches!(
        reply,
        Receipt::Trade(InventoryOperationResponseData::DepositItem {
            inventory_slot: 17,
            chest_slot: 2
        })
    ));
    assert!(draft.inventory.get_item_at(slot).is_none());
    assert!(bag.get_item_at(slot).is_some() && chest.get_item(2).is_none());
    assert!(Commit::prepare(7, 11, &bag, &mut draft).is_some());
    let edit = draft.storage.take().unwrap();
    assert!(edit.matches(&chest));
    // A later reward in an unrelated slot must survive the receipt.
    chest.add_item(weapon(30)).unwrap();
    assert!(edit.matches(&chest));
    edit.clone().apply(&mut chest);
    assert!(!edit.matches(&chest));
    assert_eq!(chest.get_item(0).unwrap().durability(), 30);
    assert_eq!(chest.get_item(2).unwrap().durability(), 60);
    let (mut draft, _) = Draft::storage_items(&bag, wallet, &chest, MOVE, 73).unwrap();
    draft.inventory.remove_from_slot(slot);
    assert!(Commit::prepare(7, 11, &bag, &mut draft).is_none());
    assert!(Draft::storage_items(&bag, wallet, &chest, WITHDRAW, 73).is_err());
    assert!(Draft::storage_items(
        &bag,
        wallet,
        &chest,
        DepositItem {
            inventory_slot: 6,
            chest_slot: 1,
            npc_unique_id: 1
        },
        72
    )
    .is_err());
}

#[test]
fn guild_transfers_keep_their_own_operations_and_need_the_same_room() {
    use InventoryOperationRequest as Ask;
    use InventoryOperationResponseData as Done;

    let mut bag = fixture();
    let slot = bag.slot_from_raw(17).unwrap();
    let mut item = *bag.get_item_at(slot).unwrap();
    let mut def = item.reference.clone();
    def.storage_unit_price = 24;
    item.reference = Box::leak(Box::new(def));
    bag.set_item(slot, item).unwrap();
    let deposit = Ask::DepositGuildItem { inventory_slot: 17, chest_slot: 2, npc_unique_id: 1 };
    let mut room = AccountChest::default();
    room.set_open_npc(Some(Entity::PLACEHOLDER));
    let storage = GuildStorage::for_test(9, room.clone());
    let wallet = GoldPouch::new(50);
    let reply = |request, storage: &GuildStorage| match Draft::guild_storage(&bag, wallet, storage, request) {
        Ok((_, Receipt::Trade(reply))) => reply,
        _ => panic!("refused"),
    };
    // No fee, although the same item costs 24 gold in personal storage.
    let (mut draft, _) = Draft::guild_storage(&bag, GoldPouch::new(0), &storage, deposit).unwrap();
    assert!(matches!(reply(deposit, &storage), Done::DepositGuildItem { inventory_slot: 17, chest_slot: 2 }));
    let commit = Commit::prepare(7, 11, &bag, &mut draft).unwrap();
    assert_eq!(commit.vault, Vault::Guild { guild: 9, holder: 11 });
    draft.storage.unwrap().apply(&mut room);
    let filled = GuildStorage::for_test(9, room);
    let withdraw = Ask::WithdrawGuildItem { chest_slot: 2, inventory_slot: 18, npc_unique_id: 1 };
    assert!(matches!(reply(withdraw, &filled), Done::WithdrawGuildItem { chest_slot: 2, inventory_slot: 18 }));
    let moved = Ask::MoveGuild { source: 2, target: 3, amount: 1, npc_unique_id: 1 };
    assert!(matches!(reply(moved, &filled), Done::MoveGuild { source_slot: 2, target_slot: 3, amount: 1 }));
    assert!(matches!(reply(Ask::DepositGuildGold { amount: 50 }, &filled), Done::DepositGuildGold { amount: 50 }));
    for bad in [Ask::DepositGuildGold { amount: 51 }, Ask::WithdrawGuildGold { amount: 1 }, DEPOSIT, withdraw] {
        assert!(Draft::guild_storage(&bag, wallet, &storage, bad).is_err());
    }
}

#[test]
fn used_pet_scrolls_never_enter_the_guild_storage() {
    use silkroad_definitions::TypeId;

    let mut reference = weapon(30).reference.clone();
    reference.common.type_id = TypeId(3, 2, 1, 2);
    let reference = Box::leak(Box::new(reference));
    let scroll = |variance| Item { reference, variance, ..weapon(30) };
    let deposit = InventoryOperationRequest::DepositGuildItem { inventory_slot: 17, chest_slot: 2, npc_unique_id: 1 };
    let swap = InventoryOperationRequest::WithdrawGuildItem { chest_slot: 2, inventory_slot: 17, npc_unique_id: 1 };
    let empty = GuildStorage::for_test(9, AccountChest::default());
    let mut room = AccountChest::default();
    room.accept_slots(vec![ChestSlotDbOp::Upsert { slot: 2, item: weapon(60) }]);
    let filled = GuildStorage::for_test(9, room);
    for (variance, used) in [(None, false), (Some(0), false), (Some(7), true)] {
        let item = scroll(variance);
        assert_eq!(crate::game::companions::is_used_scroll(&item), used);
        let mut bag = fixture();
        let slot = bag.slot_from_raw(17).unwrap();
        bag.set_item(slot, item).unwrap();
        // Taking an item out onto the scroll would swap the scroll in.
        for (storage, request) in [(&empty, deposit), (&filled, swap)] {
            let result = Draft::guild_storage(&bag, GoldPouch::new(0), storage, request);
            assert_eq!(matches!(result, Err(InventoryOperationError::InvalidStorageItem)), used);
            assert_eq!(result.is_ok(), !used);
        }
    }
}

#[test]
fn a_visit_to_the_guild_storage_changes_nothing_about_an_item() {
    let mut item = weapon(41);
    item.variance = Some(0x1234_5678_9abc);
    item.advanced = 4;
    item.sockets = [5, 0, -1];
    item.magic[0] = 99;
    let mut bag = fixture();
    let slot = bag.slot_from_raw(17).unwrap();
    bag.set_item(slot, item).unwrap();
    let original = Stored::at(0, &item);
    let mut storage = GuildStorage::for_test(9, AccountChest::default());
    let wallet = GoldPouch::new(0);
    let requests = [
        InventoryOperationRequest::DepositGuildItem { inventory_slot: 17, chest_slot: 2, npc_unique_id: 1 },
        InventoryOperationRequest::MoveGuild { source: 2, target: 5, amount: 1, npc_unique_id: 1 },
        InventoryOperationRequest::WithdrawGuildItem { chest_slot: 5, inventory_slot: 17, npc_unique_id: 1 },
    ];
    for (request, stored) in requests.into_iter().zip([Some(2), Some(5), None]) {
        let (draft, _) = Draft::guild_storage(&bag, wallet, &storage, request).unwrap();
        let edit = draft.storage.unwrap();
        edit.apply(&mut storage.room);
        bag.accept_merchant(draft.inventory);
        let now = match stored {
            Some(cell) => storage.room.get_item(cell),
            None => bag.get_item_at(slot),
        };
        assert!(Stored::at(0, now.unwrap()) == original);
    }
}

#[tokio::test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL, uses a schema that is rolled back"]
async fn guild_rows_keep_every_field_of_an_item() -> Result<(), sqlx::Error> {
    let pool = sqlx::PgPool::connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap()).await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql("CREATE SCHEMA guild_rows_test; SET LOCAL search_path TO guild_rows_test;")
        .execute(&mut *tx)
        .await?;
    sqlx::raw_sql(include_str!("../../../migrations/20261227000010_guild_storage.sql")).execute(&mut *tx).await?;
    let mut item = weapon(41);
    (item.variance, item.advanced, item.sockets) = (Some(0x1234_5678_9abc), 4, [5, 0, -1]);
    item.magic[0] = 99;
    let vault = Vault::Guild { guild: 9, holder: 11 };
    sqlx::query("INSERT INTO local_guild_storage (guild_id) VALUES (9)").execute(&mut *tx).await?;
    apply_chest_slots(&mut tx, vault, &[ChestSlotDbOp::Upsert { slot: 2, item }]).await?;
    let read = || {
        sqlx::query_as::<_, Stored>(
            "SELECT slot, item_obj_id, amount, upgrade_level, variance, durability, magic, advanced, sockets
             FROM local_guild_storage_items WHERE guild_id=9",
        )
    };
    assert!(read().fetch_all(&mut *tx).await? == [Stored::at(2, &item)]);
    let loaded = crate::game::chest::load_cells(&mut *tx, vault, 30).await?;
    assert_eq!((loaded.len(), loaded[0].variance, loaded[0].durability), (1, item.variance, Some(41)));
    assert_eq!((loaded[0].magic, loaded[0].advanced, loaded[0].sockets), (item.magic, 4, item.sockets));
    let mut chest = AccountChest::default();
    chest.accept_slots(vec![ChestSlotDbOp::Upsert { slot: 2, item }]);
    let edit = chest.plan_gold(&mut GoldPouch::new(20), true, 20).unwrap();
    assert!(edit.write(&mut tx, vault).await? && !edit.write(&mut tx, vault).await?, "never twice");
    apply_chest_slots(&mut tx, vault, &[ChestSlotDbOp::Delete { slot: 2 }]).await?;
    assert!(read().fetch_all(&mut *tx).await?.is_empty());
    tx.rollback().await
}

#[test]
fn a_committed_guild_transfer_changes_only_the_guild_room() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let tasks = TaskCreator::from(runtime.clone());
    for (result, left, stored, gone) in [
        (Outcome::Saved, 30, 20, 0),
        (Outcome::RolledBack, 50, 0, 0),
        (Outcome::Reload, 50, 0, 1),
    ] {
        let mut app = app();
        let storage = GuildStorage::for_test(9, AccountChest::default());
        let request = InventoryOperationRequest::DepositGuildGold { amount: 20 };
        let (draft, receipt) = Draft::guild_storage(&fixture(), GoldPouch::new(50), &storage, request).unwrap();
        let player = app.world_mut().spawn((fixture(), GoldPouch::new(50), AccountChest::default(), storage)).id();
        let write = app.world_mut().resource_scope(|world, mut writes: Mut<ProgressionWrites>| {
            let mut vitals = world.resource_mut::<VitalWrites>();
            writes.enqueue_wallet(&mut vitals, &tasks, 7, 11, async move { result }).unwrap()
        });
        app.world_mut().get_mut::<PlayerInventory>(player).unwrap().quest_pending = true;
        let order = Order { entity: player, draft, receipt, write, discarding: false };
        app.world_mut().resource_mut::<Pending>().0.push(order);
        let started = std::time::Instant::now();
        while app.world().resource::<Pending>().0.iter().any(|order| !order.discarding) {
            assert!(started.elapsed() < Duration::from_secs(10));
            app.update();
        }
        let world = app.world();
        assert_eq!(world.get::<GoldPouch>(player).unwrap().amount(), left);
        assert_eq!(world.get::<GuildStorage>(player).unwrap().room.gold(), stored);
        assert_eq!(world.get::<AccountChest>(player).unwrap().gold(), 0);
        assert_eq!(world.resource::<Messages<ClientDisconnectedEvent>>().len(), gone);
    }
}

#[test]
fn storage_reorder_cannot_truncate_merged_quantities() {
    use crate::game::chest::ChestSlotDbOp::Upsert;

    let mut reference = weapon(30).reference.clone();
    reference.max_stack_size = u16::MAX;
    let reference = Box::leak(Box::new(reference));
    let stack = |amount| Item {
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
        reference,
        variance: None,
        type_data: ItemTypeData::Consumable { amount },
    };
    let mut chest = AccountChest::default();
    chest.accept_slots(vec![
        Upsert {
            slot: 2,
            item: stack(1),
        },
        Upsert {
            slot: 63,
            item: stack(32767),
        },
    ]);
    let wallet = GoldPouch::new(0);
    let bag = fixture();
    assert!(Draft::storage_items(&bag, wallet, &chest, MOVE, 1).is_err());
    assert_eq!(chest.get_item(2).unwrap().stack_size(), 1);
    assert_eq!(chest.get_item(63).unwrap().stack_size(), 32767);
    chest.accept_slots(vec![Upsert {
        slot: 63,
        item: stack(32766),
    }]);
    let (draft, _) = Draft::storage_items(&bag, wallet, &chest, MOVE, 1).unwrap();
    draft.storage.unwrap().apply(&mut chest);
    assert!(chest.get_item(2).is_none());
    assert_eq!(chest.get_item(63).unwrap().stack_size(), 32767);
}

#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2 and disposable SILKROAD_TEST_DATABASE_URL"]
fn worn_gear_storage_transaction_and_reload() -> Result<(), sqlx::Error> {
    let runtime = Arc::new(Runtime::new().unwrap());
    let tasks = TaskCreator::from(runtime.clone());
    runtime.block_on(worn_gear_storage(tasks))
}

async fn storage_pool() -> Result<sqlx::PgPool, sqlx::Error> {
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
        "
        CREATE TEMP TABLE characters (id int PRIMARY KEY, user_id int, gold bigint, deletion_end timestamp);
        CREATE TEMP TABLE character_items (
            character_id int, slot smallint, item_obj_id int, upgrade_level smallint,
            variance bigint, amount smallint, durability int, magic bigint[] DEFAULT '{}', advanced smallint DEFAULT 0, sockets bigint[] DEFAULT '{-1,-1,-1}', PRIMARY KEY(character_id, slot));
        CREATE TEMP TABLE account_chest (
            user_id int PRIMARY KEY, capacity smallint DEFAULT 150, gold bigint DEFAULT 0);
        CREATE TEMP TABLE account_chest_items (
            user_id int, slot smallint, item_obj_id int, upgrade_level smallint,
            variance bigint, amount smallint, durability int, magic bigint[] DEFAULT '{}', advanced smallint DEFAULT 0, sockets bigint[] DEFAULT '{-1,-1,-1}', PRIMARY KEY(user_id, slot));
        INSERT INTO characters VALUES(11, 7, 100000, NULL);
    ",
    )
    .execute(&pool)
    .await?;
    Ok(pool)
}

#[tokio::test]
#[ignore = "requires SILKROAD_MEDIA_PK2 and disposable SILKROAD_TEST_DATABASE_URL"]
async fn dismissed_pet_storage_changes_owner_with_scroll_and_bag() -> Result<(), sqlx::Error> {
    use crate::game::companions;
    use crate::world::WorldData;
    use silkroad_definitions::TypeId;

    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841",
    ).unwrap();
    WorldData::load_data_from(&media).unwrap();
    let model = WorldData::characters().iter()
        .find(|m| m.common.type_id == TypeId(1, 2, 3, 4) && m.pickup_range.is_some()).unwrap();
    let reference = WorldData::items().iter().find(|r| r.common.type_id == TypeId(3, 2, 1, 2)).unwrap();
    let item = Item {
        reference,
        variance: Some(4444),
        type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
        ..weapon(60)
    };
    let pool = storage_pool().await?;
    sqlx::raw_sql(
        "CREATE TEMP TABLE character_pets (LIKE public.character_pets INCLUDING ALL);
         CREATE TEMP TABLE character_pet_items (LIKE public.character_pet_items INCLUDING ALL);
         CREATE TEMP TABLE character_fellows (LIKE public.character_fellows INCLUDING ALL);
         INSERT INTO characters VALUES(12,7,100000,NULL),(13,8,100000,NULL);
         INSERT INTO character_pet_items(pet_id,slot,item_obj_id,amount) VALUES(4444,0,4,3);"
    ).execute(&pool).await?;
    sqlx::query("INSERT INTO character_pets(id,character_id,scroll_ref,model_ref,name,expires_at,summoned)
                 VALUES(4444,11,$1,$2,'Rex',2000000000,true)")
        .bind(reference.common.ref_id as i32).bind(model.common.ref_id as i32).execute(&pool).await?;
    sqlx::query("INSERT INTO character_items VALUES(11,17,$1,0,4444,1,NULL)")
        .bind(reference.common.ref_id as i32).execute(&pool).await?;
    let mut bag = PlayerInventory::for_test(30);
    let slot = bag.slot_from_raw(17).unwrap();
    bag.set_item(slot, item).unwrap();
    let wallet = GoldPouch::new(100000);
    let mut chest = AccountChest::from_loaded(&load_account_chest(&pool, 7).await?);
    let (mut draft, _) = Draft::storage_items(&bag, wallet, &chest, DEPOSIT, 72).unwrap();
    let plan = Commit::prepare(7, 11, &bag, &mut draft).unwrap();
    assert!(matches!(plan.write(&pool).await, Err(sqlx::Error::RowNotFound)));
    assert!(load_account_chest(&pool, 7).await?.items.is_empty());
    sqlx::query("UPDATE character_pets SET summoned=false").execute(&pool).await?;
    sqlx::query("UPDATE character_pet_items SET item_obj_id=24610").execute(&pool).await?;
    assert!(matches!(plan.write(&pool).await, Err(sqlx::Error::RowNotFound)));
    assert!(load_account_chest(&pool, 7).await?.items.is_empty());
    sqlx::query("UPDATE character_pet_items SET item_obj_id=4").execute(&pool).await?;
    let mut sender = PetKeeper::from_stored(companions::load(&pool, 11).await?);
    assert!(sender.resting_scroll(&item).is_some());
    let Outcome::Pets(update) = plan.write(&pool).await? else { panic!("deposit failed") };
    update.apply(&mut sender, &mut chest);
    assert!(sender.resting_scroll(&item).is_none());
    assert!(matches!(plan.write(&pool).await?, Outcome::Reload));
    let mut loaded = load_account_chest(&pool, 7).await?;
    pet_storage::load_states(&pool, 7, &mut loaded).await?;
    assert!(loaded.items[0].pet_state.is_some());
    let mut chest = AccountChest::from_loaded(&loaded);
    let empty = PlayerInventory::for_test(30);
    let take = WithdrawItem { inventory_slot: 17, chest_slot: 2, npc_unique_id: 1 };
    let (mut draft, _) = Draft::storage_items(&empty, wallet, &chest, take, 72).unwrap();
    let foreign = Commit::prepare(7, 13, &empty, &mut draft).unwrap();
    assert!(matches!(foreign.write(&pool).await?, Outcome::Reload));
    let (mut draft, _) = Draft::storage_items(&empty, wallet, &chest, take, 72).unwrap();
    let plan = Commit::prepare(7, 12, &empty, &mut draft).unwrap();
    let mut recipient = PetKeeper::from_stored(companions::load(&pool, 12).await?);
    let Outcome::Pets(update) = plan.write(&pool).await? else { panic!("withdrawal failed") };
    update.apply(&mut recipient, &mut chest);
    assert!(recipient.resting_scroll(&item).is_some());
    assert!(matches!(plan.write(&pool).await?, Outcome::Reload));
    assert!(load_account_chest(&pool, 7).await?.items.is_empty());
    let restored = PetKeeper::from_stored(companions::load(&pool, 12).await?);
    assert!(restored.resting_scroll(&item).is_some());
    let row: (String, i16) = sqlx::query_as(
        "SELECT p.name, b.amount FROM character_pets p JOIN character_pet_items b ON b.pet_id=p.id
         JOIN character_items i ON i.variance=p.id AND i.character_id=p.character_id
         WHERE p.character_id=12 AND p.storage_user_id IS NULL AND b.item_obj_id=4"
    ).fetch_one(&pool).await?;
    assert_eq!(row, ("Rex".into(), 3));
    Ok(())
}

#[tokio::test]
#[ignore = "requires SILKROAD_MEDIA_PK2 and disposable SILKROAD_TEST_DATABASE_URL"]
async fn bound_account_storage_reloads_rewards_without_opening_guild_storage() -> Result<(), sqlx::Error> {
    let pool = storage_pool().await?;
    let items = crate::world::packed_test_items();
    let wallet = GoldPouch::new(100000);
    let mut room = AccountChest::default();
    room.accept_slots(vec![ChestSlotDbOp::Upsert { slot: 2, item: weapon(60) }]);
    let guild = GuildStorage::for_test(9, room);
    for id in [24610, 19611, 38362, 41177, 35141, 36249, 40583, 2200, 10128] {
        let mut bag = PlayerInventory::for_test(30);
        let slot = bag.slot_from_raw(17).unwrap();
        let item = Item {
            reference: items.find_id(id).unwrap(),
            type_data: if id == 19611 {
                ItemTypeData::Equipment { upgrade_level: 0, durability: None }
            } else {
                ItemTypeData::Consumable { amount: 1 }
            },
            variance: None,
            ..weapon(60)
        };
        bag.set_item(slot, item).unwrap();
        for req in [
            InventoryOperationRequest::DepositGuildItem { inventory_slot: 17, chest_slot: 2, npc_unique_id: 1 },
            InventoryOperationRequest::WithdrawGuildItem { inventory_slot: 17, chest_slot: 2, npc_unique_id: 1 },
        ] {
            assert!(matches!(
                Draft::guild_storage(&bag, wallet, &guild, req),
                Err(InventoryOperationError::InvalidStorageItem)
            ));
        }
        let chest = AccountChest::from_loaded_with_items(&load_account_chest(&pool, 7).await?, items);
        let result = Draft::storage_items(&bag, wallet, &chest, DEPOSIT, 72);
        if !matches!(id, 35141 | 36249 | 40583) {
            assert!(matches!(result, Err(InventoryOperationError::InvalidStorageItem)));
            continue;
        }
        let (mut draft, _) = result.unwrap();
        sqlx::query("INSERT INTO character_items VALUES(11,17,$1,0,NULL,1,NULL)")
            .bind(id as i32).execute(&pool).await?;
        let plan = Commit::prepare(7, 11, &bag, &mut draft).unwrap();
        assert!(matches!(plan.write(&pool).await?, Outcome::Saved));
        assert!(matches!(plan.write(&pool).await?, Outcome::Reload));
        let chest = AccountChest::from_loaded_with_items(&load_account_chest(&pool, 7).await?, items);
        assert_eq!(chest.get_item(2).unwrap().reference.common.ref_id, id);
        let empty = PlayerInventory::for_test(30);
        let take = WithdrawItem { inventory_slot: 17, chest_slot: 2, npc_unique_id: 1 };
        let (mut draft, _) = Draft::storage_items(&empty, wallet, &chest, take, 72).unwrap();
        let plan = Commit::prepare(7, 11, &empty, &mut draft).unwrap();
        assert!(matches!(plan.write(&pool).await?, Outcome::Saved));
        assert!(load_account_chest(&pool, 7).await?.items.is_empty());
        let restored = sqlx::query_as::<_, (i32, i16)>("DELETE FROM character_items RETURNING item_obj_id, amount")
            .fetch_all(&pool).await?;
        assert_eq!(restored, [(id as i32, 1)]);
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires SILKROAD_MEDIA_PK2 and disposable SILKROAD_TEST_DATABASE_URL"]
async fn storage_withdrawal_accepts_legacy_potions_but_checks_the_saved_stack() -> Result<(), sqlx::Error> {
    let pool = storage_pool().await?;
    let items = crate::world::packed_test_items();
    sqlx::query("INSERT INTO account_chest_items VALUES(7,63,4,0,NULL,3,0)")
        .execute(&pool).await?;
    let chest = AccountChest::from_loaded_with_items(&load_account_chest(&pool, 7).await?, items);
    let bag = PlayerInventory::for_test(30);
    let wallet = GoldPouch::new(100000);
    let (mut draft, _) = Draft::storage_items(&bag, wallet, &chest, WITHDRAW, 73).unwrap();
    let plan = Commit::prepare(7, 11, &bag, &mut draft).unwrap();

    for (count, durability) in [(2_i16, 0), (3, 1)] {
        sqlx::query("UPDATE account_chest_items SET amount=$1, durability=$2")
            .bind(count).bind(durability).execute(&pool).await?;
        assert!(matches!(plan.write(&pool).await?, Outcome::Reload));
        let saved = load_account_chest(&pool, 7).await?;
        assert_eq!(saved.items[0].amount, count as u16);
        assert_eq!(saved.items[0].durability, Some(durability as u32));
    }

    sqlx::query("UPDATE account_chest_items SET durability=0").execute(&pool).await?;
    assert!(matches!(plan.write(&pool).await?, Outcome::Saved));
    assert!(matches!(plan.write(&pool).await?, Outcome::Reload));
    assert!(load_account_chest(&pool, 7).await?.items.is_empty());
    let saved = sqlx::query_as::<_, (i64, i16, i32, i16, Option<i32>)>(
        "SELECT gold, slot, item_obj_id, amount, durability FROM characters
         JOIN character_items ON characters.id = character_id",
    ).fetch_all(&pool).await?;
    assert_eq!(saved, [(100000, 17, 4, 3, None)]);
    Ok(())
}

async fn worn_gear_storage(tasks: TaskCreator) -> Result<(), sqlx::Error> {
    use crate::comp::inventory::save_inventory;
    use crate::game::damage::{wear_hit, HITS_PER_POINT};

    let items = crate::world::packed_test_items();
    let pool = storage_pool().await?;
    let reload = || load_account_chest(&pool, 7);
    let state = || {
        sqlx::query_as::<_, (i64, i16, i32, i16, i64, Option<i32>)>(
            "SELECT gold, slot, item_obj_id, upgrade_level, variance, durability
         FROM characters JOIN character_items ON characters.id = character_id WHERE characters.id=11",
        )
        .fetch_all(&pool)
    };
    let gear = |id, variance| Item {
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
        reference: items.find_id(id).unwrap(),
        variance: Some(variance),
        type_data: ItemTypeData::Equipment {
            upgrade_level: 3,
            durability: None,
        },
    };
    let mut inv = PlayerInventory::for_test(30);
    let weapon = inv.slot_from_raw(6).unwrap();
    let bag = inv.slot_from_raw(17).unwrap();
    let sword = gear(10775, 95);
    assert_eq!(sword.durability(), 70);
    let fee = silkroad_data::itemdata::storage_deposit_fee(73, sword.reference.storage_unit_price, 1);
    assert!(fee > 0 && fee < 100000);
    let final_gold = 100000 - fee;
    inv.put_item_at(weapon, sword).unwrap();
    save_inventory(&pool, 11, &inv.changes(), None).await?;
    for _ in 1..HITS_PER_POINT {
        assert!(wear_hit(&mut inv, true).is_none());
    }
    assert_eq!(wear_hit(&mut inv, true).unwrap().durability, 69);
    inv.move_item(weapon, bag, 0).unwrap();
    // Store::submit flushes earlier wear and moves before a guarded request.
    save_inventory(&pool, 11, &inv.changes(), None).await?;
    let mut chest = AccountChest::from_loaded_with_items(&reload().await?, items);
    chest.set_open_npc(Some(Entity::PLACEHOLDER));
    let wallet = GoldPouch::new(100000);
    for (owner, id) in [(8, 11), (7, 12)] {
        let (mut draft, _) = Draft::storage_items(&inv, wallet, &chest, DEPOSIT, 73).unwrap();
        let plan = Commit::prepare(owner, id, &inv, &mut draft).unwrap();
        assert!(matches!(plan.write(&pool).await?, Outcome::Reload));
    }
    let (mut draft, _) = Draft::storage_items(&inv, wallet, &chest, DEPOSIT, 73).unwrap();
    let plan = Commit::prepare(7, 11, &inv, &mut draft).unwrap();
    for (change, restore) in [
        (
            "UPDATE account_chest SET capacity=30",
            "UPDATE account_chest SET capacity=150",
        ),
        (
            "UPDATE character_items SET durability=68",
            "UPDATE character_items SET durability=69",
        ),
        (
            "INSERT INTO account_chest_items VALUES(7,2,10739,3,123,1,NULL)",
            "DELETE FROM account_chest_items",
        ),
    ] {
        sqlx::query(change).execute(&pool).await?;
        assert!(matches!(plan.write(&pool).await?, Outcome::Reload));
        sqlx::query(restore).execute(&pool).await?;
    }
    // Force a failure on the last write, after both inventories changed in SQL.
    sqlx::query("ALTER TABLE pg_temp.characters ADD CONSTRAINT fail_write CHECK(gold=100000)")
        .execute(&pool)
        .await?;
    let mut app = app();
    app.insert_resource(DbPool::from(pool.clone())).insert_resource(tasks);
    let e = app.world_mut().spawn((inv, wallet, chest)).id();
    let mut systems =
        SystemState::<(Store, Query<(&mut PlayerInventory, &GoldPouch, &mut AccountChest)>)>::new(app.world_mut());
    for fail in [true, false] {
        let (mut store, mut players) = systems.get_mut(app.world_mut()).unwrap();
        let (mut inv, gold, mut chest) = players.get_mut(e).unwrap();
        let make = |bag: &PlayerInventory| Draft::storage_items(bag, *gold, &chest, DEPOSIT, 73).unwrap();
        let (draft, receipt) = make(&inv);
        assert!(store.start(e, 7, 11, &mut inv, draft, receipt).is_ok());
        let (draft, receipt) = make(&inv);
        assert!(store.start(e, 7, 11, &mut inv, draft, receipt).is_err());
        assert!(inv.get_item_at(bag).is_some() && chest.get_item(2).is_none());
        assert_eq!(gold.amount(), 100000);
        if !fail {
            chest.set_open_npc(None);
        }
        settle(&mut app).await;
        let inv = app.world().get::<PlayerInventory>(e).unwrap();
        let chest = app.world().get::<AccountChest>(e).unwrap();
        assert!(!inv.busy());
        assert_eq!(inv.get_item_at(bag).is_some(), fail);
        assert_eq!(chest.get_item(2).is_none(), fail);
        let gold = app.world().get::<GoldPouch>(e).unwrap().amount();
        if fail {
            assert_eq!(gold, 100000);
            assert_eq!(state().await?, [(100000, 17, 10775, 3, 95, Some(69))]);
            assert!(reload().await?.items.is_empty());
            sqlx::query("ALTER TABLE pg_temp.characters DROP CONSTRAINT fail_write")
                .execute(&pool)
                .await?;
        } else {
            assert_eq!(gold, final_gold);
            assert_eq!(chest.open_npc(), None);
            assert!(state().await?.is_empty());
        }
    }

    let mut inv = PlayerInventory::for_test(30);
    let wallet = GoldPouch::new(final_gold);
    let chest = AccountChest::from_loaded_with_items(&reload().await?, items);
    let snapshot = chest.to_protocol_payload();
    assert_eq!(snapshot.items.len(), 1);
    let row = &snapshot.items[0];
    let stored = row.content_data.equipment_data.as_ref().unwrap();
    assert_eq!(
        (
            row.slot,
            row.content_data.res_id,
            stored.plus_level,
            stored.variance,
            stored.durability
        ),
        (2, 10775, 3, 95, 69)
    );
    let (mut draft, receipt) = Draft::storage_items(&inv, wallet, &chest, MOVE, 73).unwrap();
    assert!(matches!(
        receipt,
        Receipt::Trade(InventoryOperationResponseData::MoveChest {
            source_slot: 2,
            target_slot: 63,
            amount: 1
        })
    ));
    let plan = Commit::prepare(7, 11, &inv, &mut draft).unwrap();
    sqlx::query("ALTER TABLE pg_temp.account_chest_items ADD CONSTRAINT refuse_move CHECK (slot <> 63)")
        .execute(&pool)
        .await?;
    assert!(plan.write(&pool).await.is_err());
    let unchanged = reload().await?;
    assert_eq!(unchanged.items.len(), 1);
    assert_eq!(unchanged.items[0].slot, 2);
    sqlx::query("ALTER TABLE pg_temp.account_chest_items DROP CONSTRAINT refuse_move")
        .execute(&pool)
        .await?;
    assert!(matches!(plan.write(&pool).await?, Outcome::Saved));
    assert!(matches!(plan.write(&pool).await?, Outcome::Reload));
    let chest = AccountChest::from_loaded_with_items(&reload().await?, items);
    let (mut draft, _) = Draft::storage_items(&inv, wallet, &chest, WITHDRAW, 73).unwrap();
    let plan = Commit::prepare(7, 11, &inv, &mut draft).unwrap();
    // A broken weapon cannot stand in for the worn sword.
    sqlx::query("UPDATE account_chest_items SET durability=0").execute(&pool).await?;
    assert!(matches!(plan.write(&pool).await?, Outcome::Reload));
    sqlx::query("UPDATE account_chest_items SET durability=69").execute(&pool).await?;
    sqlx::query("UPDATE account_chest_items SET variance=96")
        .execute(&pool)
        .await?;
    assert!(matches!(plan.write(&pool).await?, Outcome::Reload));
    sqlx::query("UPDATE account_chest_items SET variance=95")
        .execute(&pool)
        .await?;
    assert!(matches!(plan.write(&pool).await?, Outcome::Saved));
    inv.accept_merchant(draft.inventory);
    assert_eq!(state().await?, [(final_gold as i64, 17, 10775, 3, 95, Some(69))]);
    assert!(reload().await?.items.is_empty());
    assert!(matches!(plan.write(&pool).await?, Outcome::Reload));

    // Withdraw onto an occupied backpack slot. Both item rolls must survive.
    sqlx::query("INSERT INTO account_chest_items VALUES(7,63,10739,3,123,1,NULL)")
        .execute(&pool)
        .await?;
    let chest = AccountChest::from_loaded_with_items(&reload().await?, items);
    let (mut draft, _) = Draft::storage_items(&inv, wallet, &chest, WITHDRAW, 73).unwrap();
    assert!(matches!(
        Commit::prepare(7, 11, &inv, &mut draft).unwrap().write(&pool).await?,
        Outcome::Saved
    ));
    assert_eq!(state().await?, [(final_gold as i64, 17, 10739, 3, 123, None)]);
    let loaded = reload().await?;
    assert_eq!(loaded.items.len(), 1);
    let saved = &loaded.items[0];
    assert_eq!(
        (
            saved.slot,
            saved.reference_id,
            saved.upgrade_level,
            saved.variance,
            saved.durability
        ),
        (63, 10775, 3, Some(95), Some(69))
    );
    Ok(())
}
