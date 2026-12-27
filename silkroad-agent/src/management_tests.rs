use super::*;
use crate::population::{CapacityController, LoginQueue};
use silkroad_agent_persistence::ServerUser;

fn user() -> ServerUser {
    ServerUser {
        id: 1,
        username: "fixture".into(),
        permissions: default(),
        job: 0,
        premium_type: 0,
        premium_end: None,
    }
}

fn app(grace: u64) -> (App, LoginQueue, Entity) {
    let queue = LoginQueue::new(CapacityController::new(2), 30);
    let (token, _) = queue.reserve_spot(user()).unwrap();
    let (slot, account) = queue.hand_in_reservation(token, "fixture").unwrap();
    let mut app = App::new();
    app.init_resource::<ShutdownRequest>()
        .init_resource::<ProgressionWrites>()
        .init_resource::<Time<Real>>()
        .insert_resource(GameConfig { shutdown_grace: grace, ..default() })
        .insert_resource(queue.clone())
        .add_message::<ClientDisconnectedEvent>()
        .add_message::<AppExit>()
        .add_systems(Last, stop_when_idle);
    let session = app.world_mut().spawn(Playing(account, slot)).id();
    (app, queue, session)
}

fn step(app: &mut App, seconds: u64) -> (Vec<Entity>, Option<AppExit>) {
    app.world_mut().resource_mut::<Time<Real>>().advance_by(Duration::from_secs(seconds));
    app.update();
    let closed = app.world_mut().resource_mut::<Messages<ClientDisconnectedEvent>>().drain().map(|e| e.0).collect();
    let exit = app.world_mut().resource_mut::<Messages<AppExit>>().drain().next();
    (closed, exit)
}

#[test]
fn restart_notices_pause_only_offline_hunts_and_expire_if_cancelled_or_missed() {
    let request = ShutdownRequest::default();
    let now = std::time::Instant::now();
    for text in ["Server restart cancelled.", "Town is open", "Restart in progress?",
        "Server restart in many minutes", "Server restart in 1 hour", "Server restart in 0 seconds"] {
        request.observe_notice(text, now);
        assert!(!request.offline_paused(now));
    }
    request.observe_notice("Scheduled server restart in 15 minutes.", now);
    assert!(!request.requested());
    assert!(request.offline_paused(now + Duration::from_secs(890)));
    assert!(!request.offline_paused(now + Duration::from_secs(931)));
    request.observe_notice("Rusty will restart in 15 seconds.", now);
    assert!(request.offline_paused(now));
    request.observe_notice("Server restart canceled.", now);
    assert!(!request.offline_paused(now));
    request.request();
    assert!(request.offline_paused(now));
}

#[test]
fn shutdown_refuses_logins_then_closes_sessions_after_the_deadline() {
    let (mut app, queue, session) = app(30);
    assert_eq!(step(&mut app, 100), (vec![], None), "nothing happens without a request");
    app.world().resource::<ShutdownRequest>().request();
    assert_eq!(step(&mut app, 0), (vec![], None));
    assert!(queue.reserve_spot(user()).is_err());
    assert_eq!(step(&mut app, 29), (vec![], None));
    assert_eq!(step(&mut app, 1), (vec![session], None));
    app.world_mut().despawn(session);
    assert_eq!(step(&mut app, 0), (vec![], Some(AppExit::Success)));
}

#[test]
fn shutdown_ends_early_when_everyone_left_and_late_when_a_session_hangs() {
    let (mut early, _, session) = app(30);
    early.world().resource::<ShutdownRequest>().request();
    assert_eq!(step(&mut early, 0).1, None);
    early.world_mut().despawn(session);
    assert_eq!(step(&mut early, 1).1, Some(AppExit::Success));

    let (mut hung, _, session) = app(0);
    hung.world().resource::<ShutdownRequest>().request();
    assert_eq!(step(&mut hung, 0), (vec![session], None));
    assert_eq!(step(&mut hung, 5).1, Some(AppExit::error()));
}

#[test]
fn final_saves_are_awaited_for_a_limited_time_and_losses_are_reported() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let lost = AtomicUsize::new(0);
    let limit = Duration::from_millis(200);
    let tasks = TaskCreator::from(runtime.clone());
    tasks.spawn(async { tokio::time::sleep(Duration::from_millis(20)).await });
    assert!(finish_saves(&runtime, &tasks, &lost, limit));
    lost.store(1, Ordering::Release);
    assert!(!finish_saves(&runtime, &tasks, &lost, limit));
    lost.store(0, Ordering::Release);
    let tasks = TaskCreator::from(runtime.clone());
    tasks.spawn(std::future::pending::<()>());
    assert!(!finish_saves(&runtime, &tasks, &lost, limit));
}
