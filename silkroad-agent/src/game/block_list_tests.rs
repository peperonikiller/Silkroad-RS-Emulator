use super::*;
use crate::chat::fixture::{join, received};
use skrillax_server::DetachedPeer;
use std::sync::Arc;
use std::time::Duration;
use tokio::runtime::Runtime;

/// The pool points at a closed port, so every real query fails.
fn app(enabled: bool) -> (App, Arc<Runtime>, Entity, DetachedPeer) {
    let runtime = Arc::new(Runtime::new().unwrap());
    let _guard = runtime.enter();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(200))
        .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
    let mut config = GameConfig::default();
    config.systems.block_list = enabled;
    let mut app = App::new();
    app.insert_resource(TaskCreator::from(runtime.clone()))
        .insert_resource::<DbPool>(pool.into())
        .insert_resource(config)
        .init_resource::<ProgressionWrites>();
    install(&mut app);
    let (player, peer) = join(&mut app, 1, "Owner");
    app.world_mut().entity_mut(player).insert(BlockList::for_test(BlockKind::Whisper, 7, "Pest"));
    (app, runtime, player, peer)
}

fn request(app: &mut App, player: Entity, kind: BlockKind, action: BlockAction, name: &str) {
    app.world_mut()
        .write_message(PlayerInputEvent::new(player, BlockRequest { kind, action, name: name.into() }));
}

fn results(peer: &DetachedPeer) -> Vec<BlockResult> {
    received::<BlockReply>(peer).into_iter().map(|reply| reply.result).collect()
}

fn failure(error: BlockError) -> BlockResult {
    BlockResult::Failure { error }
}

/// Answers a running change like the database would.
fn answer(app: &mut App, player: Entity, action: BlockAction, stored: Result<Stored, sqlx::Error>) {
    let (tx, result) = tokio::sync::oneshot::channel();
    assert!(tx.send(stored).is_ok());
    let change = Pending { player, character: 1, kind: BlockKind::Whisper, action, result };
    app.world_mut().resource_mut::<Changes>().0.push(change);
    app.update();
}

#[test]
fn nothing_answers_while_the_switch_is_off() {
    let (mut app, _runtime, player, peer) = app(false);
    request(&mut app, player, BlockKind::Whisper, BlockAction::Add, "Owner");
    app.update();
    assert!(peer.sent().is_none());
    assert!(app.world().resource::<Changes>().0.is_empty());
}

#[test]
fn bad_names_get_their_own_answer_without_a_query() {
    let (mut app, _runtime, player, peer) = app(true);
    for (action, name) in [
        (BlockAction::Add, "oWNER"),
        (BlockAction::Add, "pest"),
        (BlockAction::Add, ""),
        (BlockAction::Add, "ThirteenChars"),
        (BlockAction::Remove, "Nobody"),
    ] {
        request(&mut app, player, BlockKind::Whisper, action, name);
    }
    app.update();
    assert!(app.world().resource::<Changes>().0.is_empty());
    assert_eq!(
        results(&peer),
        [
            BlockError::Yourself,
            BlockError::AlreadyBlocked,
            BlockError::UnknownCharacter,
            BlockError::UnknownCharacter,
            BlockError::Failed,
        ]
        .map(failure)
    );
    let mut lists = BlockList::default();
    lists.0[0] = (0..LIST_LIMIT as i32).map(|id| Blocked { id: id + 100, name: format!("P{id}") }).collect();
    app.world_mut().entity_mut(player).insert(lists);
    request(&mut app, player, BlockKind::Mail, BlockAction::Add, "Another");
    app.update();
    assert_eq!(results(&peer), [failure(BlockError::ListFull)]);
}

#[test]
fn a_change_counts_only_after_it_is_stored() {
    let (mut app, _runtime, player, peer) = app(true);
    let entry = || Blocked { id: 9, name: "Spammer".into() };
    let blocks = |app: &App, id| app.world().get::<BlockList>(player).unwrap().blocks(BlockKind::Whisper, id);
    answer(&mut app, player, BlockAction::Add, Err(sqlx::Error::PoolTimedOut));
    assert_eq!(results(&peer), [failure(BlockError::Failed)]);
    assert!(!blocks(&app, 9));
    answer(&mut app, player, BlockAction::Add, Ok(Err(BlockError::UnknownCharacter)));
    assert_eq!(results(&peer), [failure(BlockError::UnknownCharacter)]);
    answer(&mut app, player, BlockAction::Add, Ok(Ok(entry())));
    assert_eq!(results(&peer), [BlockResult::Success { name: "Spammer".into() }]);
    assert!(blocks(&app, 9) && blocks(&app, 7));
    assert_eq!(app.world().get::<BlockList>(player).unwrap().names()[1], ["Pest", "Spammer"]);
    answer(&mut app, player, BlockAction::Remove, Ok(Ok(entry())));
    assert_eq!(results(&peer), [BlockResult::Success { name: "Spammer".into() }]);
    assert!(!blocks(&app, 9) && blocks(&app, 7));
}

#[test]
fn a_second_change_is_refused_while_one_is_running() {
    let (mut app, _runtime, player, peer) = app(true);
    request(&mut app, player, BlockKind::Mail, BlockAction::Add, "First");
    request(&mut app, player, BlockKind::Mail, BlockAction::Add, "Second");
    app.update();
    assert_eq!(results(&peer), [failure(BlockError::Failed)]);
    assert_eq!(app.world().resource::<Changes>().0.len(), 1);
}

#[tokio::test]
#[ignore = "requires a local PostgreSQL connection, uses only temporary tables"]
async fn block_lists_round_trip() -> Result<(), sqlx::Error> {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("DATABASE_URL").unwrap())
        .await?;
    sqlx::raw_sql(
        "CREATE TEMP TABLE characters(id int primary key,server_id int,charname text,deletion_end timestamp);
         INSERT INTO characters VALUES(1,1,'Owner',NULL),(2,1,'Pest',NULL),(3,2,'Elsewhere',NULL),(4,1,'Gone','2000-01-01');",
    )
    .execute(&pool)
    .await?;
    let migration = include_str!("../../../migrations/20261227000005_block_list.sql")
        .replace("CREATE TABLE IF NOT EXISTS", "CREATE TEMP TABLE");
    sqlx::raw_sql(&migration).execute(&pool).await?;
    assert_eq!(add(pool.clone(), 1, 0, "pest".into()).await?, Ok(Blocked { id: 2, name: "Pest".into() }));
    assert_eq!(add(pool.clone(), 1, 0, "PEST".into()).await?, Err(BlockError::AlreadyBlocked));
    assert_eq!(add(pool.clone(), 1, 0, "Owner".into()).await?, Err(BlockError::Yourself));
    for name in ["Elsewhere", "Gone", "Nobody"] {
        assert_eq!(add(pool.clone(), 1, 0, name.into()).await?, Err(BlockError::UnknownCharacter));
    }
    let mut db = pool.acquire().await?;
    let names = ["OWNER".to_string(), "Gone".into()];
    assert_eq!(refusing_letters(&mut db, 2, &names).await?, HashSet::from(["owner".to_string()]));
    assert!(refusing_letters(&mut db, 4, &names).await?.is_empty());
    drop(db);
    sqlx::query("UPDATE characters SET charname='Renamed' WHERE id=2").execute(&pool).await?;
    let lists = BlockList::load(&pool, 1).await?;
    assert_eq!(lists.names(), [vec!["Renamed".to_string()], vec![], vec![]]);
    assert!(remove(pool.clone(), 1, 0, lists.0[0][0].clone()).await?.is_ok());
    assert_eq!(BlockList::load(&pool, 1).await?.names(), <[Vec<String>; 3]>::default());
    sqlx::query("INSERT INTO characters SELECT g,1,'P'||g,NULL FROM generate_series(10,10+$1::int) g")
        .bind(LIST_LIMIT as i32)
        .execute(&pool)
        .await?;
    for id in 10..10 + LIST_LIMIT {
        assert!(add(pool.clone(), 1, 2, format!("P{id}")).await?.is_ok());
    }
    assert_eq!(add(pool.clone(), 1, 2, format!("P{}", 10 + LIST_LIMIT)).await?, Err(BlockError::ListFull));
    Ok(())
}

#[test]
#[ignore = "requires a migrated disposable loopback SILKROAD_TEST_DATABASE_URL"]
fn two_players_can_block_each_other_at_once() {
    crate::game::stall::tests::database::on_test_schema("mutual_block", |pool| async move {
        let migration = include_str!("../../../migrations/20261227000005_block_list.sql");
        sqlx::raw_sql(migration).execute(&pool).await.unwrap();
        let (mut one, mut two) = (pool.begin().await.unwrap(), pool.begin().await.unwrap());
        for tx in [&mut one, &mut two] {
            sqlx::query("SET LOCAL lock_timeout = '2s'").execute(&mut **tx).await.unwrap();
        }
        // Both transactions are open, so any lock conflict fails here.
        assert!(insert(&mut one, 11, 0, "MarketTwo").await.unwrap().is_ok());
        assert!(insert(&mut two, 22, 0, "MarketOne").await.unwrap().is_ok());
        one.commit().await.unwrap();
        two.commit().await.unwrap();
    });
}
