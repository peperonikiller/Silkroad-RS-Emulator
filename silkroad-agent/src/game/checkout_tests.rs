use super::merchant::tests::{request, weapon};
use super::*;
use bevy::ecs::system::SystemState;
use std::sync::Arc;
use tokio::runtime::Runtime;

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

fn app() -> App {
    let mut app = App::new();
    app.init_resource::<Pending>()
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
                variance bigint, amount smallint, durability int, PRIMARY KEY(character_id, slot));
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
                "UPDATE character_items SET upgrade_level=7 WHERE slot=17; UPDATE characters SET deletion_end=NOW()",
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
            &mut sale.debits,
            &mut sale.inventory,
            &mut sale.gold,
            2003,
            InventoryOperationRequest::SellItem {
                slot: 17,
                amount: 1,
                npc_unique_id: 42,
            },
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
        app.world_mut()
            .resource_mut::<VitalWrites>()
            .enqueue(&tasks, &pool, 11, stale);
        let pending_save = app.world_mut().resource_mut::<VitalWrites>().take_pending(11).unwrap();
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
        pending_save.await.unwrap();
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
            variance bigint, amount smallint, durability int, PRIMARY KEY(character_id, slot));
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
