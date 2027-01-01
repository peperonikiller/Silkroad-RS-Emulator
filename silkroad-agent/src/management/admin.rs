//! Private loopback routes for the local dashboard. The browser never receives this key.
pub(crate) mod catalogue;
mod players;

async fn radar(Json(tile): Json<catalogue::Tile>) -> Json<serde_json::Value> {
    Json(crate::game::unique::report::radar::read(tile.region))
}
mod drops;
pub(crate) mod training;
#[cfg(test)]
mod tests;

use super::ShutdownRequest;
use crate::{population::LoginQueue, tasks::TaskCreator};
use axum::{
    extract::{DefaultBodyLimit, Request, State},
    http::StatusCode,
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use serde::Deserialize;
use serde_json::json;
use sqlx::PgPool;
use std::{path::PathBuf, sync::Arc};
use tokio::sync::OnceCell;

#[derive(Clone)]
pub(crate) struct Admin {
    server: i32,
    cap: u8,
    mastery_caps: [u16; 2],
    crests: bool,
    jobs: bool,
    pool: PgPool,
    queue: LoginQueue,
    shutdown: ShutdownRequest,
    tasks: TaskCreator,
    loot: crate::config::LootConfig,
    media: Arc<PathBuf>,
    indexed: Arc<OnceCell<()>>,
}

#[derive(Debug)]
enum Failure {
    Bad(&'static str),
    Conflict(&'static str),
    Unavailable,
}

impl From<sqlx::Error> for Failure {
    fn from(e: sqlx::Error) -> Self {
        tracing::error!(error=%e,"Local console database request failed");
        Self::Unavailable
    }
}
impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        let (status, error) = match self {
            Self::Bad(e) => (StatusCode::BAD_REQUEST, e),
            Self::Conflict(e) => (StatusCode::CONFLICT, e),
            Self::Unavailable => (
                StatusCode::SERVICE_UNAVAILABLE,
                "Check the agent database migrations and local game archives.",
            ),
        };
        (status, Json(json!({"error":error}))).into_response()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    term: String,
    #[serde(default)]
    offset: i64,
    #[serde(default)]
    min_level: Option<i16>,
    #[serde(default)]
    max_level: Option<i16>,
    #[serde(default)]
    family: Option<String>,
}
impl Search {
    fn query(&self) -> Result<&str, Failure> {
        if self.term.trim().is_empty() || self.term.len() > 128 || !(0..=500000).contains(&self.offset) {
            return Err(Failure::Bad("Enter a name, code or ID."));
        }
        Ok(self.term.trim())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Restart {
    pid: u32,
}

async fn restart(State(admin): State<Admin>, Json(r): Json<Restart>) -> Result<Json<serde_json::Value>, Failure> {
    if r.pid != std::process::id() || admin.shutdown.requested() || !admin.queue.try_idle_restart() {
        return Err(Failure::Conflict(
            "Agent changed or busy. Wait for all players, logins and edits to finish.",
        ));
    }
    // Admission is already closed. Allow the HTTP acknowledgement to flush before Bevy exits.
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
        admin.shutdown.request();
    });
    Ok(Json(json!({"pid":r.pid})))
}

async fn authorize(State(path): State<PathBuf>, req: Request, next: Next) -> Response {
    let key = std::fs::read_to_string(path).unwrap_or_default();
    if key.len() != 64
        || !key.bytes().all(|b| b.is_ascii_hexdigit())
        || req
            .headers()
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.strip_prefix("Bearer "))
            != Some(&key)
        || req.headers().contains_key("origin")
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    next.run(req).await
}

pub(crate) fn routes(
    server: u16,
    game: &crate::config::GameConfig,
    pool: PgPool,
    queue: LoginQueue,
    shutdown: ShutdownRequest,
    tasks: TaskCreator,
) -> Router {
    let Some(file) = std::env::var_os("SKRILLAX_SMC_SETTINGS") else {
        return Router::new();
    };
    let key = PathBuf::from(file).with_file_name("agent.key");
    let admin = Admin {
        server: server.into(),
        cap: game.max_level,
        mastery_caps: [game.masteries.chinese_per_level, game.masteries.european_per_level],
        crests: game.systems.guild_crests && game.systems.guild_extras,
        jobs: game.systems.jobs,
        loot: game.loot.clone(),
        pool,
        queue,
        shutdown,
        tasks,
        media: Arc::new(PathBuf::from(&game.data_location).join("Media.pk2")),
        indexed: Arc::default(),
    };
    Router::new()
        .route("/smc/bot-character", post(training::endpoint))
        .route("/smc/restart", post(restart))
        .route("/smc/players", post(players::players))
        .route("/smc/holdings", post(players::holdings))
        .route("/smc/radar", post(radar))
        .route("/smc/drops", post(drops::handle))
        .route("/smc/items", post(catalogue::items))
        .route("/smc/map-tile",post(catalogue::map_tile))
        .route("/smc/bot-chat",post(crate::chat::web::endpoint))
        .route("/smc/bot-maps",post(bot_maps))
        .route("/smc/world-report", post(world_report))
        .route("/smc/portraits", post(catalogue::portraits))
        .route("/smc/crest", post(players::crest))
        .route("/smc/change", post(players::change))
        .layer(DefaultBodyLimit::max(2048))
        .layer(middleware::from_fn_with_state(key, authorize))
        .with_state(admin)
}

mod report;
use report::world_report;

async fn bot_maps()->Json<serde_json::Value>{
    let fields:Vec<_>=crate::world::WorldData::teleports().values().filter(|g|g.active && !g.spawn_region.is_dungeon()).map(|g|{
        let r=g.spawn_region;
        json!([g.ref_id,g.code,(r.x() as f32-135.)*192.+g.spawn_x as f32/10.,(r.y() as f32-92.)*192.+g.spawn_z as f32/10.])
    }).collect();
    Json(json!({"fields":fields}))
}
