//! Use empty copies of the migrated schema. No accounts, sequences or
//! character records from the developer's play database are needed.
use super::*;
use crate::comp::{gold::GoldPouch, pos::Position, Health, Mana};
use crate::game::exchange::settlement::storage::CommitError;
use crate::persistence::{ProgressionWrites, VitalSnapshot, VitalWrites};
use crate::tasks::TaskCreator;
use silkroad_agent_persistence::{CharacterOwner, CharacterPersistence};
use silkroad_game_base::{GlobalPosition, Heading};
use sqlx::{
    postgres::{PgConnectOptions, PgPoolOptions},
    Connection, Executor, PgConnection, PgPool,
};
use std::time::{SystemTime, UNIX_EPOCH};

const TABLES: [&str; 10] = [
    "characters",
    "character_items",
    "character_masteries",
    "character_skills",
    "hotbar_entries",
    "character_quests",
    "account_event_claims",
    "character_macro_settings",
    "character_reverse_points",
    "character_collections",
];

async fn pool(options: &PgConnectOptions, schema: &str) -> PgPool {
    let scope = format!("SET search_path = {schema},pg_catalog");
    PgPoolOptions::new()
        .max_connections(3)
        .after_connect(move |conn, _| {
            let scope = scope.clone();
            Box::pin(async move {
                conn.execute(scope.as_str()).await?;
                Ok(())
            })
        })
        .connect_with(options.clone())
        .await
        .unwrap()
}

#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2 and a migrated disposable loopback SILKROAD_TEST_DATABASE_URL"]
fn exchange_transaction_and_reconnect() {
    let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
    let tasks = TaskCreator::from(runtime.clone());
    runtime.block_on(fixture(tasks));
}

async fn fixture(tasks: TaskCreator) {
    let options: PgConnectOptions = std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap().parse().unwrap();
    assert!(matches!(options.get_host(), "127.0.0.1" | "::1" | "localhost"));
    assert_ne!(options.get_port(), 5432, "use a separate test service");
    let mut control = PgConnection::connect_with(&options).await.unwrap();
    let schema = format!(
        "exchange_{}_{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
    );
    let mut tx = control.begin().await.unwrap();
    tx.execute(format!("CREATE SCHEMA {schema}").as_str()).await.unwrap();
    for table in TABLES {
        tx.execute(format!("CREATE TABLE {schema}.{table} (LIKE public.{table} INCLUDING DEFAULTS INCLUDING INDEXES INCLUDING CONSTRAINTS)").as_str()).await.unwrap();
    }
    // Every inserted primary key is explicit. Remove the copied defaults so
    // even an accidental new insert cannot advance a shared serial sequence.
    for table in ["characters", "character_items"] {
        tx.execute(format!("ALTER TABLE {schema}.{table} ALTER COLUMN id DROP DEFAULT").as_str())
            .await
            .unwrap();
    }
    tx.commit().await.unwrap();

    let test = tokio::spawn(run(options, schema.clone(), tasks)).await;
    let tables = TABLES.map(|name| format!("{schema}.{name}")).join(",");
    control.execute(format!("DROP TABLE {tables}").as_str()).await.unwrap();
    control.execute(format!("DROP SCHEMA {schema}").as_str()).await.unwrap();
    test.unwrap();
}

type StoredRow = (i32, i32, i16, i32, i16, i16, Option<i64>, Option<i32>);

async fn snapshot(pool: &PgPool) -> (Vec<i64>, Vec<StoredRow>) {
    let gold = sqlx::query_scalar("SELECT gold FROM characters ORDER BY id")
        .fetch_all(pool)
        .await
        .unwrap();
    let items = sqlx::query_as(
        "SELECT id,character_id,slot,item_obj_id,amount,upgrade_level,variance,durability
        FROM character_items ORDER BY id",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    (gold, items)
}

async fn run(options: PgConnectOptions, schema: String, tasks: TaskCreator) {
    let db = pool(&options, &schema).await;
    db.execute(
        "INSERT INTO characters(id,user_id,server_id,charname,character_type,scale,race,gold)
        VALUES (22,101,5,'TradeLeft',1907,0,'european',500), (11,102,5,'TradeRight',1907,0,'european',150)",
    )
    .await
    .unwrap();
    db.execute(
        "INSERT INTO character_items(id,character_id,slot,item_obj_id,amount,upgrade_level,variance,durability)
        VALUES (201,22,17,4,17,0,NULL,NULL), (202,22,19,10775,1,3,528,42),
               (303,11,17,62,80,0,NULL,NULL), (304,11,19,4,3,0,NULL,NULL),
               (305,11,6,10739,1,2,111,30)",
    )
    .await
    .unwrap();
    let ids = pair();
    let mut sessions = start(ids);
    let mut bags = [Inventory::new(49), Inventory::new(49)];
    put(&mut bags[0], 17, 4, stack(17), None);
    put(&mut bags[0], 19, 10775, gear(42), Some(528));
    put(&mut bags[1], 17, 62, stack(80), None);
    put(&mut bags[1], 19, 4, stack(3), None);
    put(
        &mut bags[1],
        6,
        10739,
        ItemTypeData::Equipment {
            upgrade_level: 2,
            durability: Some(30),
        },
        Some(111),
    );
    use silkroad_protocol::inventory::{
        InventoryOperationRequest as Request, InventoryOperationResponseData as Ack, InventoryOperationResult,
    };
    let submit = |sessions: &mut Exchanges, i: usize, req| {
        let accepted = sessions
            .offer_request(ids[i], [70, 85][i], &bags[i], [500, 150][i], &req)
            .unwrap();
        assert_eq!(accepted.peer, ids[1 - i]);
        accepted.reply
    };
    for (i, n, expected) in [(0, 19, 0), (0, 17, 1), (1, 17, 0)] {
        let reply = submit(&mut sessions, i, Request::OfferItem { inventory_slot: n });
        assert!(
            matches!(reply,InventoryOperationResult::Success(Ack::OfferItem{inventory_slot,trade_slot})
            if inventory_slot == n && trade_slot == expected)
        );
    }
    submit(&mut sessions, 0, Request::OfferGold { amount: 90 });
    submit(&mut sessions, 1, Request::OfferGold { amount: 20 });
    sessions.confirm(ids[0]).unwrap();
    sessions.confirm(ids[1]).unwrap();
    assert!(sessions.approve(ids[0]).unwrap().is_none());
    submit(&mut sessions, 1, Request::OfferGold { amount: 15 });
    assert!(sessions.approve(ids[1]).is_err());
    let ticket = sign(&mut sessions, ids);
    let plan = || ticket.prepare(parties(ids, &bags, [500, 150])).unwrap();
    let original = snapshot(&db).await;

    // Reject changes to wallets, item properties, unrelated destination
    // cells and account/shard identity. Never overwrite the newer state.
    for (alter, restore) in [
        (
            "UPDATE characters SET gold=149 WHERE id=11",
            "UPDATE characters SET gold=150 WHERE id=11",
        ),
        (
            "UPDATE characters SET user_id=99 WHERE id=22",
            "UPDATE characters SET user_id=101 WHERE id=22",
        ),
        (
            "UPDATE characters SET server_id=6 WHERE id=22",
            "UPDATE characters SET server_id=5 WHERE id=22",
        ),
        (
            "UPDATE character_items SET durability=41 WHERE id=202",
            "UPDATE character_items SET durability=42 WHERE id=202",
        ),
        (
            "UPDATE character_items SET amount=18 WHERE id=201",
            "UPDATE character_items SET amount=17 WHERE id=201",
        ),
        (
            "UPDATE character_items SET slot=18 WHERE id=304",
            "UPDATE character_items SET slot=19 WHERE id=304",
        ),
    ] {
        db.execute(alter).await.unwrap();
        let changed = snapshot(&db).await;
        assert!(matches!(plan().commit(&db).await, Err(CommitError::Stale)));
        assert_eq!(snapshot(&db).await, changed);
        db.execute(restore).await.unwrap();
    }
    assert_eq!(snapshot(&db).await, original);

    // Fail the last movement after both gold writes and the first two items.
    db.execute("ALTER TABLE character_items ADD CONSTRAINT fail_last CHECK (id <> 303 OR character_id <> 22)")
        .await
        .unwrap();
    let failure = plan().commit(&db).await;
    assert!(
        matches!(failure,Err(CommitError::Database(ref e)) if e.as_database_error().and_then(|db|db.constraint()) == Some("fail_last"))
    );
    assert_eq!(snapshot(&db).await, original);
    db.execute("ALTER TABLE character_items DROP CONSTRAINT fail_last")
        .await
        .unwrap();

    // Simulate the same packet being submitted simultaneously on two paths.
    // A save that ends meanwhile makes PostgreSQL refuse both once with 40001.
    let mut save = db.begin().await.unwrap();
    save.execute("UPDATE characters SET current_hp=current_hp WHERE id=11").await.unwrap();
    let (one, two, _) = tokio::join!(plan().commit(&db), plan().commit(&db), async {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        save.commit().await.unwrap();
    });
    assert_ne!(one.is_ok(), two.is_ok());
    let applied = one.or(two).unwrap();
    assert_eq!([applied[0].gold, applied[1].gold], [425, 225]);
    assert!(matches!(plan().commit(&db).await, Err(CommitError::Stale)));
    assert!(sessions.approve(ids[1]).is_err());
    sessions.finish(ticket);
    db.close().await;

    // Discard all connections, then use the same world join reads as login.
    let reconnected = pool(&options, &schema).await;
    let (gold, rows) = snapshot(&reconnected).await;
    assert_eq!(gold, [225, 425]);
    assert_eq!(gold.iter().sum::<i64>(), original.0.iter().sum::<i64>());
    assert_eq!(
        rows,
        [
            (201, 11, 20, 4, 17, 0, None, None),
            (202, 11, 18, 10775, 1, 3, Some(528), Some(42)),
            (303, 22, 18, 62, 80, 0, None, None),
            (304, 11, 19, 4, 3, 0, None, None),
            (305, 11, 6, 10739, 1, 2, Some(111), Some(30)),
        ]
    );
    let persistence = CharacterPersistence::new(reconnected.clone());
    for (i, name) in ["TradeLeft", "TradeRight"].iter().enumerate() {
        let loaded = persistence
            .world_join(
                CharacterOwner {
                    user_id: 101 + i as i32,
                    server_id: 5,
                },
                name,
            )
            .await
            .unwrap();
        assert_eq!(loaded.gold, applied[i].gold);
        let inv = &applied[i].inventory;
        assert_eq!(loaded.items.len(), inv.items().count());
        for stored in loaded.items {
            let item = inv.get_item_at(slot(stored.slot)).unwrap();
            assert_eq!(
                (
                    stored.reference_id,
                    stored.upgrade_level,
                    stored.amount,
                    stored.variance,
                    stored.durability
                ),
                (
                    item.reference.common.ref_id,
                    item.upgrade_level(),
                    item.stack_size(),
                    item.variance,
                    item.type_data.durability()
                )
            );
        }
    }
    queued_gold(&reconnected, &tasks, ids, applied).await;
    reconnected.close().await;
    let check = pool(&options, &schema).await;
    let (balances, final_rows) = snapshot(&check).await;
    assert_eq!(balances, [215, 435]);
    assert_eq!(final_rows, rows);
    trade_arrows_after_login(&check, ids).await;
    refusal_at_commit(&check).await;
    check.close().await;
}

// Each transaction reads what the other one writes. PostgreSQL then refuses the
// second one, and it only says so at COMMIT. Nothing of it was stored.
async fn refusal_at_commit(db: &PgPool) {
    use crate::game::exchange::settlement::storage::{finish, serializable};
    let before = snapshot(db).await;
    let (mut one, mut two) = (db.begin().await.unwrap(), db.begin().await.unwrap());
    for tx in [&mut one, &mut two] {
        serializable(tx).await.unwrap();
        tx.execute("SELECT gold FROM characters").await.unwrap();
    }
    one.execute("UPDATE characters SET gold=gold+1 WHERE id=11").await.unwrap();
    two.execute("UPDATE characters SET current_hp=current_hp WHERE id=22").await.unwrap();
    two.commit().await.unwrap();
    let refused = finish(one, Ok::<_, CommitError>(())).await;
    assert!(matches!(refused, Err(CommitError::Database(_))), "{refused:?}");
    assert_eq!(snapshot(db).await, before);
}

// A premium consumable outside the offer may have legacy zero durability.
// Rebuild both bags through the same item conversion used by world join.
async fn trade_arrows_after_login(db: &PgPool, ids: [Entity; 2]) {
    use crate::comp::inventory::PlayerInventory;
    use silkroad_protocol::inventory::InventoryOperationRequest;

    db.execute(
        "INSERT INTO character_items(id,character_id,slot,item_obj_id,amount,upgrade_level,variance,durability)
         VALUES (401,22,29,22605,1,0,0,0), (402,11,35,62,250,0,NULL,NULL)",
    )
    .await
    .unwrap();
    let persistence = CharacterPersistence::new(db.clone());
    let mut bags = [Inventory::new(49), Inventory::new(49)];
    for (i, name) in ["TradeLeft", "TradeRight"].iter().enumerate() {
        let loaded = persistence
            .world_join(CharacterOwner { user_id: 101 + i as i32, server_id: 5 }, name)
            .await
            .unwrap();
        for row in loaded.items {
            let reference = crate::world::packed_test_items().find_id(row.reference_id).unwrap();
            let item = PlayerInventory::stored_item(reference, &row).unwrap();
            bags[i].set_item(slot(row.slot), item).unwrap();
        }
    }
    let mut sessions = start(ids);
    sessions
        .offer_request(ids[1], 85, &bags[1], 215, &InventoryOperationRequest::OfferItem { inventory_slot: 35 })
        .unwrap();
    let ticket = sign(&mut sessions, ids);
    let plan = || ticket.prepare(parties(ids, &bags, [435, 215])).unwrap();
    // Keep rejecting real changes, even in the slot outside the offer.
    db.execute("UPDATE character_items SET durability=1 WHERE id=401").await.unwrap();
    assert!(matches!(plan().commit(db).await, Err(CommitError::Stale)));
    db.execute("UPDATE character_items SET durability=0 WHERE id=401").await.unwrap();
    plan().commit(db).await.unwrap();
    assert!(matches!(plan().commit(db).await, Err(CommitError::Stale)));
    let (gold, rows) = snapshot(db).await;
    assert_eq!(gold, [215, 435]);
    assert!(rows.contains(&(401, 22, 29, 22605, 1, 0, Some(0), Some(0))));
    assert!(rows.contains(&(402, 22, 17, 62, 250, 0, None, None)));
    assert_eq!(rows.iter().filter(|r| r.3 == 62).map(|r| r.4).sum::<i16>(), 330);
}

async fn queued_gold(db: &PgPool, tasks: &TaskCreator, ids: [Entity; 2], applied: [Outcome; 2]) {
    let mut sessions = start(ids);
    sessions.gold(ids[1], 10, 225).unwrap();
    let ticket = sign(&mut sessions, ids);
    let inventories = applied.map(|state| state.inventory);
    let plan = ticket.prepare(parties(ids, &inventories, [425, 225])).unwrap();
    let mut writes = ProgressionWrites::default();
    let mut vitals = VitalWrites::default();
    let snapshot = |hp, gold| {
        VitalSnapshot::new(
            &Position::new(GlobalPosition(cgmath::Vector3::new(1000., 2., 300.)), Heading(0.0)),
            &Health::new(hp),
            &Mana::with_max(100),
            &GoldPouch::new(gold),
        )
    };

    // Both older snapshots must run before validation, so the stored gold
    // goes back to the authoritative values used to construct this plan.
    db.execute("UPDATE characters SET gold=1").await.unwrap();
    vitals.enqueue(&mut writes, tasks, db, 102, 11, snapshot(90, 250));
    vitals.enqueue(&mut writes, tasks, db, 101, 22, snapshot(90, 400));
    // The same 25 gold is dropped by one player and picked up by the
    // other immediately before trading. No intervening periodic saves.
    let mut a = GoldPouch::new(400);
    let mut b = GoldPouch::new(250);
    assert!(writes.ground_gold(&mut vitals, tasks, db, 102, 11, &mut b, 225, true));
    assert!(writes.ground_gold(&mut vitals, tasks, db, 101, 22, &mut a, 425, true));
    assert_eq!((a.amount(), b.amount()), (425, 225));
    assert!(!writes.ground_gold(&mut vitals, tasks, db, 101, 22, &mut a, u64::MAX, true));
    let mut operation = plan.enqueue(db, tasks, &mut writes, &mut vitals).unwrap();
    assert!(!writes.ground_gold(&mut vitals, tasks, db, 102, 11, &mut b, 1, true));
    assert_eq!((a.amount(), b.amount()), (425, 225));
    // Simulate logout now and a periodic snapshot after the transaction
    // finished but before the world has consumed its result.
    vitals.enqueue(&mut writes, tasks, db, 102, 11, snapshot(75, 225));
    let reloads = [101, 102].map(|user| {
        let db = db.clone();
        writes.enqueue(tasks, user, async move {
            sqlx::query_scalar::<_, i64>("SELECT gold FROM characters WHERE user_id=$1")
                .bind(user)
                .fetch_one(&db)
                .await
                .unwrap()
        })
    });
    let result = (&mut operation.result).await.unwrap().unwrap();
    vitals.enqueue(&mut writes, tasks, db, 101, 22, snapshot(60, 425));
    assert_eq!(result.map(|outcome| outcome.gold), [435, 215]);
    operation.release(&mut vitals);
    sessions.finish(ticket);
    for (read, expected) in reloads.into_iter().zip([435, 215]) {
        assert_eq!(read.await.unwrap(), expected);
    }
    for user in [101, 102] {
        writes.enqueue(tasks, user, async {}).await.unwrap();
    }
    let rows = sqlx::query_as::<_, (i32, i64)>("SELECT current_hp,gold FROM characters ORDER BY id")
        .fetch_all(db)
        .await
        .unwrap();
    assert_eq!(rows, [(75, 215), (60, 435)]);
    tasks.drain().await;
}
