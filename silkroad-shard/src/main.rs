use silkroad_cluster_proto::region_bind::RegionBindConfigFile;
use silkroad_shard::admin_api::run_admin_server;
use silkroad_shard::cluster_server::run_cluster_server;
use silkroad_shard::state::{ShardConfig, ShardState};
use sqlx::postgres::PgPoolOptions;
use std::path::PathBuf;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

fn load_region_bindings() -> Option<RegionBindConfigFile> {
    let path = std::env::var("SILKROAD_REGION_BIND_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("configs/cluster/region_bind_assoc.toml"));
    let raw = std::fs::read_to_string(&path).ok()?;
    let parsed = toml::from_str::<RegionBindConfigFile>(&raw).ok()?;
    info!(path = %path.display(), areas = parsed.areas.len(), "Loaded _RefRegionBindAssocServer bindings");
    Some(parsed)
}

fn load_config() -> ShardConfig {
    let path = std::env::var("SILKROAD_SHARD_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("configs/cluster/shard.toml"));
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Ok(cfg) = toml::from_str::<ShardConfig>(&raw) {
            info!(path = %path.display(), "Loaded silkroad-shard config");
            return cfg;
        }
    }
    ShardConfig::default()
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();
    let cfg = load_config();
    let cluster_listener = TcpListener::bind(cfg.cluster_listen_addr)
        .await
        .expect("Failed to bind silkroad-shard cluster listener");
    let admin_listener = TcpListener::bind(cfg.admin_listen_addr)
        .await
        .expect("Failed to bind silkroad-shard private Admin API");

    let db_url = std::env::var("DATABASE_URL")
        .ok()
        .or_else(|| cfg.database_url.clone())
        .unwrap_or_else(|| "postgresql://skrillax@127.0.0.1:5432/skrillax".to_string());
    let db = match PgPoolOptions::new().max_connections(5).connect(&db_url).await {
        Ok(pool) => {
            let _ = sqlx::query(
                "ALTER TABLE public.news ADD COLUMN IF NOT EXISTS category VARCHAR(32) NOT NULL DEFAULT 'Notice'",
            )
            .execute(&pool)
            .await;
            info!("Connected silkroad-shard to PostgreSQL for Launcher News / SMC persistence");
            Some(pool)
        },
        Err(err) => {
            warn!(error = %err, "silkroad-shard could not connect to PostgreSQL; Launcher News API disabled");
            None
        },
    };

    let state = ShardState::with_db(cfg, db);
    if let Some(bindings) = load_region_bindings() {
        state.load_region_bindings(&bindings).await;
    }
    let cancel = CancellationToken::new();

    let ctrl_cancel = cancel.clone();
    tokio::spawn(async move {
        let _ = tokio::signal::ctrl_c().await;
        ctrl_cancel.cancel();
    });

    let c_task = tokio::spawn(run_cluster_server(
        cluster_listener,
        state.clone(),
        cancel.clone(),
    ));
    let a_task = tokio::spawn(run_admin_server(
        admin_listener,
        state.clone(),
        cancel.clone(),
    ));

    let _ = tokio::join!(c_task, a_task);
}
