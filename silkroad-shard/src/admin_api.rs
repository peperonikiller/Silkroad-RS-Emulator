use crate::state::{NodeSnapshot, ShardState};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use silkroad_cluster_proto::region_bind::AreaBindingStatus;
use silkroad_cluster_proto::{GoldAlertRecord, PartyMatchListing};
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

#[derive(Debug, Serialize)]
pub struct ClusterStatusResponse {
    pub shard_id: u16,
    pub shard_name: String,
    pub inspection_mode: bool,
    pub total_online_players: u32,
    pub total_active_monsters: u32,
    pub total_ai_players: u32,
    pub nodes: Vec<NodeSnapshot>,
    pub region_bindings: Vec<AreaBindingStatus>,
    pub active_party_matches: Vec<PartyMatchListing>,
    pub recent_gold_alerts: Vec<GoldAlertRecord>,
}

#[derive(Debug, Deserialize)]
pub struct RegionBindUpdateRequest {
    pub area_name: String,
    /// `0` = Disabled/Unloaded, `1..N` = GameServer ID.
    pub assoc_server: u16,
}

#[derive(Debug, Deserialize)]
pub struct NoticeRequest {
    pub message: String,
}

#[derive(Debug, Deserialize)]
pub struct InspectionRequest {
    pub enabled: bool,
}

#[derive(Debug, Deserialize)]
pub struct ShutdownRequest {
    pub reason: String,
}

#[derive(Debug, Serialize)]
pub struct ActionAck {
    pub ok: bool,
    pub notified_nodes: usize,
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct LauncherNewsRow {
    id: i32,
    category: String,
    title: String,
    body: String,
    date: DateTime<Utc>,
    visible: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LauncherNewsItem {
    pub id: i32,
    pub category: String,
    pub title: String,
    pub body: String,
    pub date: String,
    pub visible: bool,
}

impl From<LauncherNewsRow> for LauncherNewsItem {
    fn from(r: LauncherNewsRow) -> Self {
        Self {
            id: r.id,
            category: r.category,
            title: r.title,
            body: r.body,
            date: r.date.format("%Y-%m-%d %H:%M UTC").to_string(),
            visible: r.visible,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateLauncherNewsRequest {
    #[serde(default = "default_news_category")]
    pub category: String,
    pub title: String,
    pub body: String,
    #[serde(default = "default_visible_true")]
    pub visible: bool,
    /// Optional hex/named heading color for silkroad.exe HTMLDrawer (e.g. `#FFFF00`, `Yellow`, `#00FFFF`).
    #[serde(default)]
    pub header_color: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateLauncherNewsRequest {
    pub id: i32,
    #[serde(default = "default_news_category")]
    pub category: String,
    pub title: String,
    pub body: String,
    pub visible: bool,
    #[serde(default)]
    pub header_color: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ToggleLauncherNewsRequest {
    pub id: i32,
    pub visible: bool,
}

#[derive(Debug, Deserialize)]
pub struct DeleteLauncherNewsRequest {
    pub id: i32,
}

fn default_news_category() -> String {
    "Notice".to_string()
}

fn default_visible_true() -> bool {
    true
}

fn sanitize_html_color(raw: Option<&str>) -> String {
    let candidate = raw.unwrap_or("#FFFF00").trim();
    if candidate.is_empty() {
        return "#FFFF00".to_string();
    }
    let valid_hex = candidate.starts_with('#')
        && candidate.len() == 7
        && candidate[1..].chars().all(|c| c.is_ascii_hexdigit());
    let valid_name = candidate.len() <= 24 && candidate.chars().all(|c| c.is_ascii_alphabetic());
    if valid_hex || valid_name {
        candidate.to_string()
    } else {
        "#FFFF00".to_string()
    }
}

/// Formats a launcher notice body for `silkroad.exe`'s built-in `HTMLDrawer` (`<font color="..."><b>...</b></font>`, `<br>`).
/// - If the body already contains `<font` or `<br` tags, it is kept verbatim (allowing full manual HTML control).
/// - Otherwise, lines starting with `## ` or `[Section]` are highlighted in bold `header_color`,
///   and a colored bold main heading derived from `raw_title` is prepended at the top (matching the official launcher style).
pub fn format_launcher_body_html(raw_title: &str, raw_body: &str, header_color: Option<&str>) -> String {
    let trimmed = raw_body.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("<font") || lower.contains("<br") || lower.contains("<p") {
        return trimmed.to_string();
    }

    let color = sanitize_html_color(header_color);
    let clean_heading = raw_title
        .trim()
        .split_once("] ")
        .map(|(_, rest)| rest.trim())
        .unwrap_or_else(|| raw_title.trim());

    let mut html_lines: Vec<String> = Vec::new();
    if !clean_heading.is_empty() {
        html_lines.push(format!("<font color=\"{color}\"><b>{clean_heading}</b></font>"));
        html_lines.push(String::new());
    }

    for line in trimmed.lines() {
        let l = line.trim_end_matches('\r');
        let lt = l.trim();
        if let Some(rest) = lt.strip_prefix("## ") {
            html_lines.push(format!("<font color=\"{color}\"><b>{}</b></font>", rest.trim()));
        } else if lt.starts_with('[') && lt.ends_with(']') && lt.len() >= 3 {
            html_lines.push(format!("<font color=\"{color}\"><b>{lt}</b></font>"));
        } else {
            html_lines.push(l.to_string());
        }
    }

    html_lines.join("<br>")
}

fn format_launcher_title(category: &str, raw_title: &str) -> (String, String) {
    let cat = {
        let trimmed = category.trim();
        if trimmed.is_empty() {
            "Notice".to_string()
        } else {
            trimmed.chars().take(32).collect()
        }
    };
    let t = raw_title.trim();
    let final_title = if t.starts_with('[') {
        t.to_string()
    } else {
        format!("[{cat}] {t}")
    };
    (cat, final_title)
}

fn verify_admin_token(headers: &HeaderMap, expected: &str) -> Result<(), StatusCode> {
    let auth = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .ok_or(StatusCode::UNAUTHORIZED)?;
    let token = auth
        .strip_prefix("Bearer ")
        .ok_or(StatusCode::UNAUTHORIZED)?;
    if token.len() != expected.len() {
        return Err(StatusCode::FORBIDDEN);
    }
    let mut diff = 0u8;
    for (a, b) in token.bytes().zip(expected.bytes()) {
        diff |= a ^ b;
    }
    if diff == 0 {
        Ok(())
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}

async fn health() -> &'static str {
    "OK"
}

async fn cluster_status(
    State(state): State<Arc<ShardState>>,
    headers: HeaderMap,
) -> Result<Json<ClusterStatusResponse>, StatusCode> {
    verify_admin_token(&headers, &state.config.admin_token)?;
    let inner = state.inner.read().await;
    let mut nodes: Vec<NodeSnapshot> = inner.nodes.values().map(|n| n.snapshot.clone()).collect();
    nodes.sort_by(|a, b| a.node_id.cmp(&b.node_id));
    let total_online_players = nodes.iter().map(|n| n.metrics.online_players).sum();
    let total_active_monsters = nodes.iter().map(|n| n.metrics.active_monsters).sum();
    let total_ai_players = nodes.iter().map(|n| n.metrics.active_ai_players).sum();

    Ok(Json(ClusterStatusResponse {
        shard_id: state.config.shard_id,
        shard_name: state.config.shard_name.clone(),
        inspection_mode: inner.inspection_mode,
        total_online_players,
        total_active_monsters,
        total_ai_players,
        nodes,
        region_bindings: inner.region_bindings.area_summary(),
        active_party_matches: inner.party_matches.values().cloned().collect(),
        recent_gold_alerts: inner.gold_alerts.iter().cloned().collect(),
    }))
}

async fn post_region_bind(
    State(state): State<Arc<ShardState>>,
    headers: HeaderMap,
    Json(req): Json<RegionBindUpdateRequest>,
) -> Result<Json<Vec<AreaBindingStatus>>, StatusCode> {
    verify_admin_token(&headers, &state.config.admin_token)?;
    let updated = state.set_area_binding(req.area_name, req.assoc_server).await;
    Ok(Json(updated))
}

async fn post_notice(
    State(state): State<Arc<ShardState>>,
    headers: HeaderMap,
    Json(req): Json<NoticeRequest>,
) -> Result<Json<ActionAck>, StatusCode> {
    verify_admin_token(&headers, &state.config.admin_token)?;
    let notified_nodes = state.broadcast_notice(req.message).await;
    Ok(Json(ActionAck {
        ok: true,
        notified_nodes,
    }))
}

async fn post_inspection(
    State(state): State<Arc<ShardState>>,
    headers: HeaderMap,
    Json(req): Json<InspectionRequest>,
) -> Result<Json<ActionAck>, StatusCode> {
    verify_admin_token(&headers, &state.config.admin_token)?;
    state.set_inspection_mode(req.enabled).await;
    let count = state.inner.read().await.nodes.len();
    Ok(Json(ActionAck {
        ok: true,
        notified_nodes: count,
    }))
}

async fn post_shutdown(
    State(state): State<Arc<ShardState>>,
    headers: HeaderMap,
    Json(req): Json<ShutdownRequest>,
) -> Result<Json<ActionAck>, StatusCode> {
    verify_admin_token(&headers, &state.config.admin_token)?;
    let notified_nodes = state.broadcast_shutdown(req.reason).await;
    Ok(Json(ActionAck {
        ok: true,
        notified_nodes,
    }))
}

async fn get_launcher_news(
    State(state): State<Arc<ShardState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<LauncherNewsItem>>, StatusCode> {
    verify_admin_token(&headers, &state.config.admin_token)?;
    let pool = state.db.as_ref().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let rows = sqlx::query_as::<_, LauncherNewsRow>(
        "SELECT id, category, title, body, date, visible FROM public.news ORDER BY date DESC, id DESC",
    )
    .fetch_all(pool)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

async fn post_launcher_news(
    State(state): State<Arc<ShardState>>,
    headers: HeaderMap,
    Json(req): Json<CreateLauncherNewsRequest>,
) -> Result<Json<LauncherNewsItem>, StatusCode> {
    verify_admin_token(&headers, &state.config.admin_token)?;
    let pool = state.db.as_ref().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    if req.title.trim().is_empty() || req.body.trim().is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }
    let (category, title) = format_launcher_title(&req.category, &req.title);
    let formatted_body = format_launcher_body_html(&title, &req.body, req.header_color.as_deref());
    let item: LauncherNewsItem = sqlx::query_as::<_, LauncherNewsRow>(
        "INSERT INTO public.news (category, title, body, date, visible) VALUES ($1, $2, $3, NOW(), $4) \
         RETURNING id, category, title, body, date, visible",
    )
    .bind(category)
    .bind(title)
    .bind(formatted_body)
    .bind(req.visible)
    .fetch_one(pool)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .into();
    info!(id = item.id, title = %item.title, visible = item.visible, "Published launcher news via SMC");
    Ok(Json(item))
}

async fn post_launcher_news_update(
    State(state): State<Arc<ShardState>>,
    headers: HeaderMap,
    Json(req): Json<UpdateLauncherNewsRequest>,
) -> Result<Json<LauncherNewsItem>, StatusCode> {
    verify_admin_token(&headers, &state.config.admin_token)?;
    let pool = state.db.as_ref().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    if req.title.trim().is_empty() || req.body.trim().is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }
    let (category, title) = format_launcher_title(&req.category, &req.title);
    let formatted_body = format_launcher_body_html(&title, &req.body, req.header_color.as_deref());
    let item: LauncherNewsItem = sqlx::query_as::<_, LauncherNewsRow>(
        "UPDATE public.news SET category = $1, title = $2, body = $3, visible = $4 WHERE id = $5 \
         RETURNING id, category, title, body, date, visible",
    )
    .bind(category)
    .bind(title)
    .bind(formatted_body)
    .bind(req.visible)
    .bind(req.id)
    .fetch_optional(pool)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .ok_or(StatusCode::NOT_FOUND)?
    .into();
    info!(id = item.id, title = %item.title, visible = item.visible, "Updated launcher news via SMC");
    Ok(Json(item))
}

async fn post_launcher_news_toggle(
    State(state): State<Arc<ShardState>>,
    headers: HeaderMap,
    Json(req): Json<ToggleLauncherNewsRequest>,
) -> Result<Json<LauncherNewsItem>, StatusCode> {
    verify_admin_token(&headers, &state.config.admin_token)?;
    let pool = state.db.as_ref().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let item: LauncherNewsItem = sqlx::query_as::<_, LauncherNewsRow>(
        "UPDATE public.news SET visible = $1 WHERE id = $2 \
         RETURNING id, category, title, body, date, visible",
    )
    .bind(req.visible)
    .bind(req.id)
    .fetch_optional(pool)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .ok_or(StatusCode::NOT_FOUND)?
    .into();
    info!(id = item.id, visible = item.visible, "Toggled launcher news visibility via SMC");
    Ok(Json(item))
}

async fn post_launcher_news_delete(
    State(state): State<Arc<ShardState>>,
    headers: HeaderMap,
    Json(req): Json<DeleteLauncherNewsRequest>,
) -> Result<Json<ActionAck>, StatusCode> {
    verify_admin_token(&headers, &state.config.admin_token)?;
    let pool = state.db.as_ref().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let affected = sqlx::query("DELETE FROM public.news WHERE id = $1")
        .bind(req.id)
        .execute(pool)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .rows_affected();
    if affected == 0 {
        return Err(StatusCode::NOT_FOUND);
    }
    info!(id = req.id, "Deleted launcher news via SMC");
    Ok(Json(ActionAck {
        ok: true,
        notified_nodes: affected as usize,
    }))
}

pub fn build_admin_router(state: Arc<ShardState>) -> Router {
    Router::new()
        .route("/admin/health", get(health))
        .route("/admin/cluster/status", get(cluster_status))
        .route("/admin/region-bind", post(post_region_bind))
        .route("/admin/notice", post(post_notice))
        .route("/admin/inspection", post(post_inspection))
        .route("/admin/shutdown", post(post_shutdown))
        .route("/admin/launcher-news", get(get_launcher_news).post(post_launcher_news))
        .route("/admin/launcher-news/update", post(post_launcher_news_update))
        .route("/admin/launcher-news/toggle", post(post_launcher_news_toggle))
        .route("/admin/launcher-news/delete", post(post_launcher_news_delete))
        .with_state(state)
}

pub async fn run_admin_server(
    listener: TcpListener,
    state: Arc<ShardState>,
    cancel: CancellationToken,
) {
    let addr = listener.local_addr().unwrap();
    if addr.ip().is_unspecified() {
        warn!(%addr, "SECURITY WARNING: Admin API bound to 0.0.0.0 — bind to 127.0.0.1 or WireGuard VPN interface in production!");
    } else {
        info!(%addr, "silkroad-shard private Admin API (for Windows SMC) ready");
    }
    let router = build_admin_router(state);
    let _ = axum::serve(listener, router)
        .with_graceful_shutdown(async move { cancel.cancelled().await })
        .await;
}
