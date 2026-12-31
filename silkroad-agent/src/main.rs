#![allow(clippy::type_complexity)]

mod agent;
mod chat;
mod cluster_router;
mod cmd;
mod comp;
mod config;
mod event;
mod ext;
#[cfg(test)]
mod full_schedule;
mod game;
mod input;
mod login;
mod mall;
mod management;
mod net;
mod persistence;
mod population;
mod schema;
mod server_plugin;
mod sync;
mod tasks;
mod world;

use crate::agent::AgentPlugin;
use crate::cmd::CommandPlugin;
use crate::config::get_config;
use crate::ext::{CharacterPersistenceResource, DbPool, UserPersistenceResource};
use crate::game::GamePlugin;
use crate::input::ReceivePlugin;
use crate::login::LoginPlugin;
use crate::mall::MallPlugin;
use crate::net::NetworkPlugin;
use crate::persistence::PersistencePlugin;
use crate::population::{CapacityController, LoginQueue};
use crate::server_plugin::ServerPlugin;
use crate::sync::SynchronizationPlugin;
use crate::tasks::TaskCreator;
use crate::world::WorldPlugin;
use bevy::diagnostic::{DiagnosticsPlugin, LogDiagnosticsPlugin};
use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy::time::TimePlugin;
use login::web::WebServer;
use rand::distr::Alphanumeric;
use rand::{rng, RngExt};
use silkroad_agent_persistence::{CharacterPersistence, ServerPersistence, ServerRegistration, UserPersistence};
use std::net::{Ipv4Addr, SocketAddr};
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;
use tracing::info;

fn main() {
    let configuration = get_config();
    let server_id = configuration.server_id;
    let cluster_cfg = cluster_router::ClusterBridgeConfig::load(server_id).unwrap_or_else(|error| {
        eprintln!("{error}");
        std::process::exit(1);
    });
    let external_addr = match &configuration.external_address {
        Some(addr) => SocketAddr::from_str(addr),
        None => format!("127.0.0.1:{}", configuration.listen_port).parse(),
    }
    .expect("External address should be 'ip:port'.");

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(4)
        .thread_name("async-worker")
        .build()
        .expect("Should be able to create tokio runtime");
    let runtime = Arc::new(runtime);

    let capacity_manager = CapacityController::new(configuration.max_player_count);
    let queue = LoginQueue::new(capacity_manager.clone(), 30);

    let db_pool = runtime
        .block_on(configuration.database.create_pool())
        .expect("Should be able to create db pool");

    match runtime.block_on(schema::missing_migrations(&db_pool)) {
        Ok(missing) if missing.is_empty() => {},
        Ok(missing) => {
            eprintln!("The database lacks these migrations. Run `cargo run --locked -p silkroad-migrate`, then start the agent again:");
            missing.iter().for_each(|name| eprintln!("  {name}"));
            std::process::exit(1);
        },
        Err(error) => {
            eprintln!("The tables of the database could not be read: {error}");
            std::process::exit(1);
        },
    }

    let token: String = rng().sample_iter(&Alphanumeric).take(30).map(char::from).collect();

    let server_persistence = ServerPersistence::new(db_pool.clone());
    runtime
        .block_on(server_persistence.register(ServerRegistration {
            identifier: server_id,
            name: configuration.name.clone(),
            region: configuration.region.clone(),
            listen_address: external_addr,
            rpc_address: configuration.rpc_address.clone(),
            rpc_port: configuration.rpc_port,
            token: token.clone(),
        }))
        .expect("Should be able to register server");

    let rpc_listen_address = SocketAddr::from((
        configuration.rpc_listen_address.unwrap_or(Ipv4Addr::UNSPECIFIED),
        configuration.rpc_port,
    ));
    let user_persistence = UserPersistence::new(db_pool.clone());
    let tasks = TaskCreator::from(runtime.clone());
    let shutdown = management::ShutdownRequest::default();
    let shutdown_signal = shutdown.clone();
    skrillax_server::management::on_managed_shutdown(move || shutdown_signal.request());

    let listen_addr = format!("{}:{}", configuration.listen_address, configuration.listen_port)
        .parse()
        .expect("Just created address should be in a valid format");
    let character_persistence = CharacterPersistence::new(db_pool.clone());

    let cluster_bridge = cluster_router::AgentClusterBridge::default();
    cluster_bridge.spawn_shard_link(&runtime, cluster_cfg, external_addr, shutdown.clone());

    info!("Listening for clients");
    let mut app = App::new();
    game::community::install(&mut app);
    app.add_plugins(LogPlugin::default())
        .add_plugins(DiagnosticsPlugin)
        .add_plugins(LogDiagnosticsPlugin {
            debug: true,
            wait_duration: Duration::from_secs(5),
            ..default()
        })
        .add_plugins(TimePlugin)
        .add_plugins(TaskPoolPlugin::default())
        .insert_resource(tasks.clone())
        .insert_resource(shutdown.clone())
        .insert_resource(cluster_bridge)
        .insert_resource::<CharacterPersistenceResource>(character_persistence.into())
        .insert_resource::<UserPersistenceResource>(user_persistence.clone().into())
        .insert_resource::<DbPool>(db_pool.clone().into())
        .add_plugins(ServerPlugin::new(configuration.game.clone(), server_id))
        .add_plugins(NetworkPlugin::new(listen_addr, runtime.clone()))
        .add_plugins(ReceivePlugin)
        .add_plugins(SynchronizationPlugin)
        .add_plugins(AgentPlugin)
        .add_plugins(PersistencePlugin)
        .add_plugins(WorldPlugin)
        .add_plugins(LoginPlugin::new(queue.clone()))
        .add_plugins(GamePlugin)
        .add_plugins(MallPlugin)
        .add_plugins(CommandPlugin)
        .add_systems(Update, cluster_router::sync_cluster_metrics_and_notices)
        .add_systems(Last, management::stop_when_idle.after(net::despawn_disconnected));

    let listener = runtime
        .block_on(async { tokio::net::TcpListener::bind(rpc_listen_address).await })
        .expect("Should be able to bind Agent RPC");
    let world = rpc_listen_address.ip().is_loopback().then(|| {
        login::web::WorldStatus::new(
            &configuration.game,
            app.world().resource::<ext::Navmesh>().region_count(),
            app.world()
                .resource::<game::quest::StarterQuests>()
                .available_count(configuration.game.max_level),
        )
    });
    let admin = if rpc_listen_address.ip().is_loopback() {
        management::admin::routes(server_id, &configuration.game, db_pool, queue.clone(), shutdown, tasks.clone())
    } else {
        axum::Router::new()
    };
    let web = runtime.spawn(WebServer::run(
        server_id,
        user_persistence,
        queue,
        capacity_manager,
        token,
        listener,
        world,
        admin,
    ));
    skrillax_server::management::report_managed_ready();
    let lost_saves = app.world().resource::<persistence::ProgressionWrites>().lost_sessions();
    let exit = app.run();
    web.abort();
    let save_limit = Duration::from_secs(configuration.game.shutdown_save_timeout);
    let saved = management::finish_saves(&runtime, &tasks, &lost_saves, save_limit);
    // Leave without dropping the runtime. The web task also holds it, and the
    // last owner would drop it on one of its own threads, which panics or hangs.
    std::process::exit(i32::from(!saved || exit.is_error()));
}
