//! Empty copies of the migrated tables in a schema of their own. The tests
//! never see the accounts or characters of the developer's database.
use super::*;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{Connection, Executor, PgConnection, PgPool};

/// Item rows as character, slot and amount.
pub(in crate::game) async fn bags(pool: &PgPool) -> Vec<(i32, i16, i16)> {
    sqlx::query_as("SELECT character_id, slot, amount FROM character_items ORDER BY 1, 2").fetch_all(pool).await.unwrap()
}

pub(in crate::game) async fn gold(pool: &PgPool) -> Vec<i64> {
    sqlx::query_scalar("SELECT gold FROM characters ORDER BY id").fetch_all(pool).await.unwrap()
}

/// Characters 11, 22 and 33 on accounts 101, 102 and 103 with 1,000 gold each.
/// Character 11 has 17 HP potions (item 4) in the first bag slot.
pub(in crate::game) fn on_test_schema<F, Fut>(name: &str, test: F)
where
    F: FnOnce(PgPool) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    Runtime::new().unwrap().block_on(async move {
        let options: PgConnectOptions = std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap().parse().unwrap();
        assert!(matches!(options.get_host(), "127.0.0.1" | "::1" | "localhost"));
        assert_ne!(options.get_port(), 5432, "use a separate test service");
        let schema = format!("{name}_{}", std::process::id());
        let mut control = PgConnection::connect_with(&options).await.unwrap();
        control.execute(format!("CREATE SCHEMA {schema}").as_str()).await.unwrap();
        for table in ["characters", "character_items", "consignment_listings"] {
            // A sequence of its own keeps the shared one untouched.
            let sql = format!(
                "CREATE TABLE {schema}.{table} (LIKE public.{table}
                 INCLUDING DEFAULTS INCLUDING INDEXES INCLUDING CONSTRAINTS);
                 CREATE SEQUENCE {schema}.{table}_ids START 1000;
                 ALTER TABLE {schema}.{table} ALTER COLUMN id SET DEFAULT nextval('{schema}.{table}_ids')"
            );
            sqlx::raw_sql(&sql).execute(&mut control).await.unwrap();
        }
        let scope = format!("SET search_path = {schema},pg_catalog");
        let pool = PgPoolOptions::new()
            .max_connections(4)
            .after_connect(move |conn, _| {
                let scope = scope.clone();
                Box::pin(async move { conn.execute(scope.as_str()).await.map(|_| ()) })
            })
            .connect_with(options)
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO characters(id,user_id,server_id,charname,character_type,scale,race,gold) VALUES
             (11,101,5,'MarketOne',1907,0,'european',1000), (22,102,5,'MarketTwo',1907,0,'european',1000),
             (33,103,5,'MarketThree',1907,0,'european',1000);
             INSERT INTO character_items(character_id,slot,item_obj_id,amount) VALUES (11,17,4,17)",
        )
        .execute(&pool)
        .await
        .unwrap();
        let result = tokio::spawn(test(pool.clone())).await;
        pool.close().await;
        control.execute(format!("DROP SCHEMA {schema} CASCADE").as_str()).await.unwrap();
        result.unwrap();
    });
}

/// The bag that matches the potions stored above.
pub(in crate::game) fn stored_bag(amount: u16) -> Inventory {
    let mut bag = Inventory::new(20);
    bag.set_item(slot(17), stack(crate::world::packed_test_items().find_id(4).unwrap(), amount)).unwrap();
    bag.changes();
    bag
}

#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2 and a migrated disposable loopback SILKROAD_TEST_DATABASE_URL"]
fn a_sale_is_stored_once_and_a_stale_plan_changes_nothing() {
    on_test_schema("stall", |pool| async move {
        let mut stall = stall();
        let mut bags_now = [stored_bag(17), Inventory::new(20)];
        stall.add(&bags_now[0], 0, 17, 5, 70).unwrap();
        stall.set_open(true, Duration::ZERO).unwrap();
        let good = stall.for_sale(0, REOPEN_DELAY).unwrap();
        let prepare = |bags: &[Inventory; 2], gold, good| {
            let mut sides = sides(bags, gold);
            for (side, account) in sides.iter_mut().zip([101, 102]) {
                side.account = account;
            }
            Sale::prepare(sides, good).unwrap()
        };
        let (first, repeated) =
            (prepare(&bags_now, [1000, 1000], &good), prepare(&bags_now, [1000, 1000], &good));
        let after = first.commit(&pool).await.unwrap();
        assert!(repeated.commit(&pool).await.is_err());
        assert_eq!(bags(&pool).await, [(11, 17, 12), (22, 17, 5)]);
        assert_eq!(gold(&pool).await, [1070, 930, 1000]);

        // The rest of the stack moves as the original row.
        bags_now = after.map(|side| side.inventory);
        let mut stall = super::stall();
        stall.add(&bags_now[0], 0, 17, 12, 30).unwrap();
        stall.set_open(true, Duration::ZERO).unwrap();
        let good = stall.for_sale(0, REOPEN_DELAY).unwrap();
        prepare(&bags_now, [1070, 930], &good).commit(&pool).await.unwrap();
        assert_eq!(bags(&pool).await, [(22, 17, 5), (22, 18, 12)]);
        assert_eq!(gold(&pool).await, [1100, 900, 1000]);
    });
}
