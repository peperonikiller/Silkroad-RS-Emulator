use silkroad_gameserver::cluster_link::{run_agent_ingress, run_shard_link};
use silkroad_gameserver::config::GameServerConfig;
use silkroad_gameserver::tick_engine::WorldTickEngine;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::Mutex;
use tokio::time::{interval, Duration};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

fn load_config() -> GameServerConfig {
    let path = std::env::var("SILKROAD_GAMESERVER_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("configs/cluster/gameserver_1.toml"));
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Ok(cfg) = toml::from_str::<GameServerConfig>(&raw) {
            info!(path = %path.display(), node_id = %cfg.node_id, "Loaded silkroad-gameserver config");
            return cfg;
        }
    }
    GameServerConfig::default()
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();
    let cfg = load_config();
    let ingress_listener = TcpListener::bind(cfg.agent_ingress_addr)
        .await
        .expect("Failed to bind GameServer Agent ingress listener");

    let engine = Arc::new(Mutex::new(WorldTickEngine::new(
        cfg.ai_stagger_buckets,
        cfg.perf.slow_tick_warn_ms,
    )));
    let cancel = CancellationToken::new();

    let ctrl_cancel = cancel.clone();
    tokio::spawn(async move {
        let _ = tokio::signal::ctrl_c().await;
        ctrl_cancel.cancel();
    });

    // Main deterministic simulation loop
    let tick_engine = engine.clone();
    let tick_cancel = cancel.clone();
    let tick_ms = cfg.perf.tick_interval_ms.max(10);
    let tick_task = tokio::spawn(async move {
        let mut ticker = interval(Duration::from_millis(tick_ms));
        loop {
            tokio::select! {
                _ = tick_cancel.cancelled() => break,
                _ = ticker.tick() => {
                    let mut guard = tick_engine.lock().await;
                    let (_us, _eval) = guard.step_tick();
                }
            }
        }
    });

    let ingress_task = tokio::spawn(run_agent_ingress(
        ingress_listener,
        cfg.clone(),
        engine.clone(),
        cancel.clone(),
    ));

    let shard_task = tokio::spawn(async move {
        if let Err(e) = run_shard_link(cfg, engine, cancel.clone()).await {
            warn!(error = %e, "Shard link exited");
        }
    });

    let _ = tokio::join!(tick_task, ingress_task, shard_task);
}
