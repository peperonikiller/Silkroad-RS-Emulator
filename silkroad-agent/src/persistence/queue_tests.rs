use super::*;
use crate::persistence::paired::BalanceWrite;
use std::sync::Mutex;
use tokio::runtime::Runtime;

type Log = Arc<Mutex<Vec<&'static str>>>;

fn with_tasks(test: impl AsyncFnOnce(TaskCreator)) {
    let runtime = Arc::new(Runtime::new().unwrap());
    let tasks = TaskCreator::from(runtime.clone());
    runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(20), test(tasks))
            .await
            .expect("queue should not stall");
    });
}

fn record(log: &Log, name: &'static str) -> impl FnMut() -> std::future::Ready<Result<(), sqlx::Error>> + Send + 'static {
    let log = log.clone();
    move || {
        log.lock().unwrap().push(name);
        std::future::ready(Ok(()))
    }
}

#[test]
fn a_later_save_never_overtakes_one_that_is_being_retried() {
    with_tasks(async |tasks| {
        let mut writes = ProgressionWrites::default();
        let log = Log::default();
        let (seen, mut failures) = (log.clone(), 2);
        writes.save(&tasks, 1, "first", move || {
            seen.lock().unwrap().push(if failures > 0 { "failed" } else { "first" });
            let result = if failures > 0 { Err(sqlx::Error::PoolTimedOut) } else { Ok(()) };
            failures = i32::max(failures - 1, 0);
            std::future::ready(result)
        });
        writes.save(&tasks, 1, "second", record(&log, "second"));
        // Another account does not wait for this one.
        writes.enqueue(&tasks, 2, async {}).await.unwrap();
        assert!(!log.lock().unwrap().contains(&"second"));
        assert_eq!(writes.enqueue_join(&tasks, 1, async { 7 }).await, Ok(7));
        assert_eq!(*log.lock().unwrap(), ["failed", "failed", "first", "second"]);
        assert_eq!(writes.lost_sessions().load(Ordering::Acquire), 0);
    });
}

#[test]
fn a_lost_save_stops_everything_queued_behind_it() {
    with_tasks(async |tasks| {
        let mut writes = ProgressionWrites::default();
        let mut vitals = VitalWrites::default();
        let log = Log::default();
        writes.save(&tasks, 1, "rejected", || std::future::ready(Err(sqlx::Error::RowNotFound)));
        writes.save(&tasks, 1, "later", record(&log, "later"));
        let operation = writes.enqueue(&tasks, 1, async { unreachable!("built on a lost save") });
        let wallet: BalanceWrite<(), 1> = writes
            .enqueue_wallet(&mut vitals, &tasks, 1, 11, async { panic!("built on a lost save") })
            .unwrap();
        let join = writes.enqueue_join(&tasks, 1, async { panic!("loaded stale data") });
        assert!(operation.await.is_err());
        assert!(wallet.result.await.is_err());
        assert!(join.await.is_err());
        assert!(log.lock().unwrap().is_empty());
        assert_eq!(writes.lost_sessions().load(Ordering::Acquire), 1);
        writes.forget_finished();
        assert_eq!(writes.accounts.len(), 1, "a failed account waits for its session to end");
        assert_eq!(writes.enqueue(&tasks, 2, async { 3 }).await, Ok(3));
    });
}

#[test]
fn retries_end_with_the_budget_and_the_queue_stays_bounded() {
    with_tasks(async |tasks| {
        let mut writes = ProgressionWrites::default();
        writes.save_within(&tasks, 1, "outage", Duration::from_millis(250), || {
            std::future::ready(Err(sqlx::Error::PoolTimedOut))
        });
        assert!(writes.enqueue(&tasks, 1, async {}).await.is_err());

        // A stalled attempt is not cancelled, but it cannot collect saves forever.
        let (open, gate) = watch::channel(false);
        writes.save(&tasks, 2, "stalled", move || {
            let gate = gate.clone();
            async move {
                finished(Some(gate)).await;
                Ok::<_, sqlx::Error>(())
            }
        });
        let log = Log::default();
        for _ in 0..MAX_QUEUED_SAVES * 2 {
            writes.save(&tasks, 2, "flood", record(&log, "flood"));
        }
        let queue = &writes.accounts[&2];
        assert!(queue.state.failed());
        assert_eq!(queue.state.queued.load(Ordering::Acquire), MAX_QUEUED_SAVES);
        open.send(true).unwrap();
        assert!(writes.enqueue(&tasks, 2, async {}).await.is_err());
        assert!(log.lock().unwrap().is_empty());
    });
}

#[test]
fn a_rejoin_waits_for_saves_and_is_refused_when_they_take_too_long() {
    with_tasks(async |tasks| {
        let mut writes = ProgressionWrites::default();
        let (open, gate) = oneshot::channel::<()>();
        let log = Log::default();
        let _ = writes.enqueue(&tasks, 1, gate);
        let refused = writes.join_within(&tasks, 1, Duration::from_millis(50), async { panic!("loaded stale data") });
        writes.save(&tasks, 1, "last", record(&log, "last"));
        assert!(refused.await.is_err());
        assert!(log.lock().unwrap().is_empty(), "a refused join must not let later saves pass");
        let seen = log.clone();
        let mut join = writes.enqueue_join(&tasks, 1, async move { seen.lock().unwrap().clone() });
        assert!(matches!(join.try_recv(), Err(oneshot::error::TryRecvError::Empty)));
        open.send(()).unwrap();
        assert_eq!(join.await.unwrap(), ["last"]);

        writes.begin_shutdown();
        assert!((writes.enqueue_join(&tasks, 1, async {}).await).is_err());
        writes.save(&tasks, 1, "final", record(&log, "final"));
        writes.enqueue(&tasks, 1, async {}).await.unwrap();
        assert_eq!(*log.lock().unwrap(), ["last", "final"]);
    });
}

#[test]
fn only_temporary_errors_are_retried() {
    assert!(sqlx::Error::PoolTimedOut.retryable());
    assert!(sqlx::Error::Io(std::io::ErrorKind::ConnectionReset.into()).retryable());
    assert!(CharacterReadError::Database(sqlx::Error::PoolTimedOut).retryable());
    assert!(!sqlx::Error::RowNotFound.retryable());
    assert!(!sqlx::Error::PoolClosed.retryable());
    assert!(!CharacterWriteError::ValueOutOfRange { field: "gold" }.retryable());
}

#[test]
fn only_a_lost_connection_leaves_a_write_uncertain() {
    let of = |result| WriteOutcome::of(result, 11, "test");
    assert_eq!(of(Ok(1)), WriteOutcome::Stored);
    assert_eq!(of(Ok(0)), WriteOutcome::Rejected);
    assert_eq!(of(Err(sqlx::Error::PoolTimedOut)), WriteOutcome::Rejected);
    assert_eq!(of(Err(sqlx::Error::Io(std::io::ErrorKind::ConnectionReset.into()))), WriteOutcome::Uncertain);
    assert_eq!(of(Err(sqlx::Error::WorkerCrashed)), WriteOutcome::Uncertain);
}

#[test]
fn a_lost_save_ends_the_session_and_then_frees_the_account() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let tasks = TaskCreator::from(runtime.clone());
    let mut app = App::new();
    app.init_resource::<ProgressionWrites>()
        .add_message::<ClientDisconnectedEvent>()
        .add_systems(Update, end_failed_sessions);
    let [failing, healthy] = [1, 2].map(|account| {
        app.world_mut().spawn(player(account)).id()
    });
    let settled = {
        let mut writes = app.world_mut().resource_mut::<ProgressionWrites>();
        writes.save(&tasks, 1, "rejected", || std::future::ready(Err(sqlx::Error::RowNotFound)));
        writes.enqueue(&tasks, 1, async {})
    };
    assert!(runtime.block_on(settled).is_err());
    app.update();
    let ended: Vec<_> = app
        .world_mut()
        .resource_mut::<Messages<ClientDisconnectedEvent>>()
        .drain()
        .map(|event| event.0)
        .collect();
    assert_eq!(ended, [failing]);
    let refused = app.world_mut().resource_mut::<ProgressionWrites>().enqueue_join(&tasks, 1, async {});
    assert!(runtime.block_on(refused).is_err(), "no rejoin while the old session is still there");
    // The refusal arrives a moment before its queue entry is finished.
    while !app.world().resource::<ProgressionWrites>().accounts[&1].finished() {
        std::thread::yield_now();
    }
    app.world_mut().despawn(failing);
    app.update();
    let join = app.world_mut().resource_mut::<ProgressionWrites>().enqueue_join(&tasks, 1, async { 5 });
    assert_eq!(runtime.block_on(join), Ok(5));
    assert!(app.world().get_entity(healthy).is_ok());
}

fn player(account: i32) -> Player {
    use silkroad_game_base::{Character, Race, SpawningState, Stats};
    Player {
        preferences: crate::game::social::Preferences::new(0),
        timers: default(),
        user: silkroad_agent_persistence::ServerUser {
            id: account,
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

#[tokio::test]
async fn only_a_rolled_back_transaction_is_repeated() {
    let mut tries = 0;
    let stored = retry_rolled_back(|| {
        tries += 1;
        std::future::ready(if tries < 3 { Err(sqlx::Error::PoolTimedOut) } else { Ok("stored") })
    })
    .await;
    assert_eq!((stored.unwrap(), tries), ("stored", 3));

    let mut tries = 0;
    let failed: Result<(), _> = retry_rolled_back(|| {
        tries += 1;
        std::future::ready(Err(sqlx::Error::PoolTimedOut))
    })
    .await;
    assert!(failed.is_err());
    assert_eq!(tries, ROLLED_BACK_ATTEMPTS);

    let mut tries = 0;
    let rejected: Result<(), _> = retry_rolled_back(|| {
        tries += 1;
        std::future::ready(Err(sqlx::Error::RowNotFound))
    })
    .await;
    assert!(rejected.is_err());
    assert_eq!(tries, 1);
}
