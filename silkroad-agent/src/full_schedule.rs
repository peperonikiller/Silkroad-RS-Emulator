//! Builds the same app as `main`, without the network plugins and the database.
//! Bevy reports conflicting queries and missing resources only when a schedule runs.
use super::*;
use crate::event::{ClientConnectedEvent, ClientDisconnectedEvent};
use std::path::Path;

/// Run this test on its own. It changes the working directory, because the
/// loot and starter gear settings are relative to the repository root.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2 with Data.pk2 beside it, and run this test alone"]
fn full_schedule_initialises_and_runs() {
    run(true, false);
}

/// The same with every system turned off. Run it on its own too.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2 with Data.pk2 beside it, and run this test alone"]
fn full_schedule_runs_without_the_new_systems() {
    run(false, false);
}

#[test]
#[ignore = "requires staged winter Media.pk2 and neighboring Data.pk2. Run alone"]
fn full_schedule_winter_bosses_and_so_ok() {
    run(true, true);
}

fn run(systems: bool, winter: bool) {
    let media = std::path::absolute(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap()).unwrap();
    std::env::set_current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()).unwrap();
    // Only the tracked defaults. A developer's own settings stay out of the test.
    let mut game = ::config::Config::builder()
        .add_source(::config::File::from_str(
            include_str!("../conf/default.toml"),
            ::config::FileFormat::Toml,
        ))
        .set_override("game.data-location", media.parent().unwrap().to_str().unwrap())
        .unwrap()
        .build()
        .unwrap()
        .try_deserialize::<crate::config::GameServerConfig>()
        .unwrap()
        .game;
    // Zero leaves out the schedule runner. The test drives each tick.
    game.desired_ticks = 0;
    if !systems {
        game.systems = crate::config::SystemsConfig::NONE;
    }
    assert_eq!(
        (game.systems.companions, game.systems.target_support),
        (systems, systems)
    );
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let _guard = runtime.enter();
    // Nothing listens there, so every query fails without a database.
    let pool = sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(200))
        .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
    let mut app = App::new();
    app.add_plugins((DiagnosticsPlugin, TimePlugin, TaskPoolPlugin::default()))
        .insert_resource(TaskCreator::from(runtime.clone()))
        .insert_resource(management::ShutdownRequest::default())
        .insert_resource(cluster_router::AgentClusterBridge::default())
        .insert_resource::<CharacterPersistenceResource>(CharacterPersistence::new(pool.clone()).into())
        .insert_resource::<UserPersistenceResource>(UserPersistence::new(pool.clone()).into())
        .insert_resource::<DbPool>(pool.into())
        .add_plugins(ServerPlugin::new(game, 1))
        // NetworkPlugin would open a port.
        .add_message::<ClientDisconnectedEvent>()
        .add_message::<ClientConnectedEvent>()
        .add_systems(Last, net::despawn_disconnected)
        .add_plugins((
            ReceivePlugin,
            SynchronizationPlugin,
            AgentPlugin,
            PersistencePlugin,
            WorldPlugin,
        ))
        .add_plugins(LoginPlugin::new(LoginQueue::new(CapacityController::new(10), 30)))
        .add_plugins((GamePlugin, MallPlugin, CommandPlugin))
        .add_systems(Update, cluster_router::sync_cluster_metrics_and_notices)
        .add_systems(Last, management::stop_when_idle.after(net::despawn_disconnected));
    app.finish();
    app.cleanup();
    if winter {
        crate::game::events::seasonal::simulate_final_wave(app.world_mut());
    }
    for _ in 0..20 {
        app.update();
        std::thread::sleep(Duration::from_millis(20));
    }
    let monsters = app
        .world_mut()
        .query::<&crate::comp::monster::Monster>()
        .iter(app.world())
        .count();
    let entities = app
        .world_mut()
        .query::<&crate::comp::GameEntity>()
        .iter(app.world())
        .count();
    assert!(entities > monsters, "NPCs should be in the world");
    assert!(app.should_exit().is_none());
    if winter {
        use crate::comp::{monster::SpawnedBy, GameEntity};
        let world = app.world_mut();
        let mut bosses = world
            .query::<(&GameEntity, &SpawnedBy)>()
            .iter(world)
            .filter_map(|(id, by)| match by {
                SpawnedBy::Winter(_, Some(slot)) => Some((*slot, id.ref_id)),
                _ => None,
            })
            .collect::<Vec<_>>();
        bosses.sort_unstable();
        assert_eq!(bosses, [(0, 44434), (1, 44434), (2, 44434), (3, 44435)]);
        use silkroad_data::DataEntry;
        let hosts = world
            .query::<(&GameEntity, &crate::game::events::HoldsEvent)>()
            .iter(world)
            .filter(|(id, _)| {
                crate::world::WorldData::characters()
                    .find_id(id.ref_id)
                    .is_some_and(|data| data.code() == "NPC_CH_EVENT_KISAENG1")
            })
            .count();
        assert!(hosts > 0, "expected an active So-Ok");
        let genies = world
            .query::<(&GameEntity, &crate::game::events::HoldsEvent)>()
            .iter(world)
            .filter(|(id, _)| id.ref_id == 41370)
            .count();
        assert!(genies >= 5, "expected five Homeless Genies, found {genies}");
        for manager in 40771..=40775 {
            assert!(world.query::<&GameEntity>().iter(world).any(|id| id.ref_id == manager), "missing daily manager {manager}");
        }
    }
}
