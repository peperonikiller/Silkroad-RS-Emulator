//! Private Admin API client for the Native Windows SMC Desktop App.
//! Connects strictly over loopback (`127.0.0.1:15900`) or private WireGuard VPN + Bearer Token.

use serde::{Deserialize, Serialize};
use silkroad_cluster_proto::region_bind::AreaBindingStatus;
use silkroad_cluster_proto::{GoldAlertRecord, NodeKind, NodeMetrics, PartyMatchListing, RegionAssignment};
use std::net::SocketAddr;

#[derive(Debug, Clone, Deserialize)]
pub struct NodeSnapshot {
    pub node_id: String,
    pub node_kind: NodeKind,
    pub gs_id: u16,
    pub service_addr: SocketAddr,
    pub assignment: Option<RegionAssignment>,
    pub metrics: NodeMetrics,
    pub last_seen_utc: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ClusterStatus {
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

#[derive(Debug, Clone, Deserialize)]
pub struct ActionAck {
    pub ok: bool,
    pub notified_nodes: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LauncherNewsItem {
    pub id: i32,
    pub category: String,
    pub title: String,
    pub body: String,
    pub date: String,
    pub visible: bool,
}

#[derive(Debug, Serialize)]
struct NoticeBody<'a> {
    message: &'a str,
}

#[derive(Debug, Serialize)]
struct InspectionBody {
    enabled: bool,
}

#[derive(Debug, Serialize)]
struct RegionBindBody<'a> {
    area_name: &'a str,
    assoc_server: u16,
}

#[derive(Debug, Serialize)]
struct ShutdownBody<'a> {
    reason: &'a str,
}

#[derive(Debug, Serialize)]
struct CreateLauncherNewsBody<'a> {
    category: &'a str,
    title: &'a str,
    body: &'a str,
    visible: bool,
    header_color: &'a str,
}

#[derive(Debug, Serialize)]
struct ToggleLauncherNewsBody {
    id: i32,
    visible: bool,
}

#[derive(Debug, Serialize)]
struct DeleteLauncherNewsBody {
    id: i32,
}

#[derive(Clone)]
pub struct SmcClient {
    base_url: String,
    admin_token: String,
    http: reqwest::Client,
}

impl SmcClient {
    pub fn new(base_url: impl Into<String>, admin_token: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            admin_token: admin_token.into(),
            http: reqwest::Client::new(),
        }
    }

    pub async fn fetch_status(&self) -> Result<ClusterStatus, String> {
        let url = format!("{}/admin/cluster/status", self.base_url);
        let resp = self
            .http
            .get(&url)
            .bearer_auth(&self.admin_token)
            .send()
            .await
            .map_err(|e| format!("Connection error ({url}): {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {} from {url}", resp.status()));
        }
        resp.json::<ClusterStatus>()
            .await
            .map_err(|e| format!("JSON decode error: {e}"))
    }

    pub async fn send_notice(&self, message: &str) -> Result<ActionAck, String> {
        let url = format!("{}/admin/notice", self.base_url);
        let resp = self
            .http
            .post(&url)
            .bearer_auth(&self.admin_token)
            .json(&NoticeBody { message })
            .send()
            .await
            .map_err(|e| format!("Notice failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {} from {url}", resp.status()));
        }
        resp.json::<ActionAck>()
            .await
            .map_err(|e| format!("JSON decode error: {e}"))
    }

    pub async fn set_inspection(&self, enabled: bool) -> Result<ActionAck, String> {
        let url = format!("{}/admin/inspection", self.base_url);
        let resp = self
            .http
            .post(&url)
            .bearer_auth(&self.admin_token)
            .json(&InspectionBody { enabled })
            .send()
            .await
            .map_err(|e| format!("Inspection toggle failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {} from {url}", resp.status()));
        }
        resp.json::<ActionAck>()
            .await
            .map_err(|e| format!("JSON decode error: {e}"))
    }

    pub async fn set_region_bind(
        &self,
        area_name: &str,
        assoc_server: u16,
    ) -> Result<Vec<AreaBindingStatus>, String> {
        let url = format!("{}/admin/region-bind", self.base_url);
        let resp = self
            .http
            .post(&url)
            .bearer_auth(&self.admin_token)
            .json(&RegionBindBody {
                area_name,
                assoc_server,
            })
            .send()
            .await
            .map_err(|e| format!("Region bind update failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {} from {url}", resp.status()));
        }
        resp.json::<Vec<AreaBindingStatus>>()
            .await
            .map_err(|e| format!("JSON decode error: {e}"))
    }

    pub async fn trigger_shutdown(&self, reason: &str) -> Result<ActionAck, String> {
        let url = format!("{}/admin/shutdown", self.base_url);
        let resp = self
            .http
            .post(&url)
            .bearer_auth(&self.admin_token)
            .json(&ShutdownBody { reason })
            .send()
            .await
            .map_err(|e| format!("Shutdown request failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {} from {url}", resp.status()));
        }
        resp.json::<ActionAck>()
            .await
            .map_err(|e| format!("JSON decode error: {e}"))
    }

    pub async fn fetch_launcher_news(&self) -> Result<Vec<LauncherNewsItem>, String> {
        let url = format!("{}/admin/launcher-news", self.base_url);
        let resp = self
            .http
            .get(&url)
            .bearer_auth(&self.admin_token)
            .send()
            .await
            .map_err(|e| format!("Fetch launcher news failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {} from {url}", resp.status()));
        }
        resp.json::<Vec<LauncherNewsItem>>()
            .await
            .map_err(|e| format!("JSON decode error: {e}"))
    }

    pub async fn create_launcher_news(
        &self,
        category: &str,
        title: &str,
        body: &str,
        visible: bool,
        header_color: &str,
    ) -> Result<LauncherNewsItem, String> {
        let url = format!("{}/admin/launcher-news", self.base_url);
        let resp = self
            .http
            .post(&url)
            .bearer_auth(&self.admin_token)
            .json(&CreateLauncherNewsBody {
                category,
                title,
                body,
                visible,
                header_color,
            })
            .send()
            .await
            .map_err(|e| format!("Publish launcher news failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {} from {url}", resp.status()));
        }
        resp.json::<LauncherNewsItem>()
            .await
            .map_err(|e| format!("JSON decode error: {e}"))
    }

    pub async fn toggle_launcher_news(&self, id: i32, visible: bool) -> Result<LauncherNewsItem, String> {
        let url = format!("{}/admin/launcher-news/toggle", self.base_url);
        let resp = self
            .http
            .post(&url)
            .bearer_auth(&self.admin_token)
            .json(&ToggleLauncherNewsBody { id, visible })
            .send()
            .await
            .map_err(|e| format!("Toggle launcher news failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {} from {url}", resp.status()));
        }
        resp.json::<LauncherNewsItem>()
            .await
            .map_err(|e| format!("JSON decode error: {e}"))
    }

    pub async fn delete_launcher_news(&self, id: i32) -> Result<ActionAck, String> {
        let url = format!("{}/admin/launcher-news/delete", self.base_url);
        let resp = self
            .http
            .post(&url)
            .bearer_auth(&self.admin_token)
            .json(&DeleteLauncherNewsBody { id })
            .send()
            .await
            .map_err(|e| format!("Delete launcher news failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {} from {url}", resp.status()));
        }
        resp.json::<ActionAck>()
            .await
            .map_err(|e| format!("JSON decode error: {e}"))
    }
}

/// Format launcher news rows for SMC GUI panel or CLI output.
pub fn format_launcher_news_report(items: &[LauncherNewsItem]) -> String {
    let mut s = String::new();
    s.push_str("=== LAUNCHER NOTICES (Gateway 0xA104 / public.news) ===\r\n");
    if items.is_empty() {
        s.push_str("  (no launcher notices yet — publish one above!)\r\n");
        return s;
    }
    for n in items {
        let vis = if n.visible { "VISIBLE" } else { "HIDDEN" };
        let preview = n.body.replace("\r\n", " | ").replace('\n', " | ");
        s.push_str(&format!(
            "  #{} [{}] [{}] {} ({})\r\n    {}\r\n\r\n",
            n.id, vis, n.category, n.title, n.date, preview
        ));
    }
    s
}

/// Format cluster status cleanly for both Windows SMC GUI text panel and CLI output.
pub fn format_status_report(st: &ClusterStatus) -> String {
    let mut s = String::new();
    s.push_str(&format!(
        "=== SILKROAD SMC — SHARD #{} ({}) ===\r\n",
        st.shard_id, st.shard_name
    ));
    s.push_str(&format!(
        "Mode: {} | Players: {} | AI Players: {} | Monsters: {} | PartyMatches: {} | Gold Alerts: {}\r\n\r\n",
        if st.inspection_mode { "INSPECTION (LOCKED)" } else { "ONLINE (OPEN)" },
        st.total_online_players,
        st.total_ai_players,
        st.total_active_monsters,
        st.active_party_matches.len(),
        st.recent_gold_alerts.len()
    ));

    s.push_str("--- CONNECTED CLUSTER NODES ---\r\n");
    if st.nodes.is_empty() {
        s.push_str("  (no nodes connected)\r\n");
    } else {
        for n in &st.nodes {
            s.push_str(&format!(
                "  [{:?}] {} (GS_ID={}) @ {} | Players={} Mobs={} | Tick avg={:.2}ms p95={:.2}ms max={:.2}ms\r\n",
                n.node_kind,
                n.node_id,
                n.gs_id,
                n.service_addr,
                n.metrics.online_players,
                n.metrics.active_monsters,
                n.metrics.avg_tick_us as f64 / 1000.0,
                n.metrics.p95_tick_us as f64 / 1000.0,
                n.metrics.max_tick_us as f64 / 1000.0,
            ));
        }
    }

    s.push_str("\r\n--- _RefRegionBindAssocServer (0=OFF/UNLOADED, 1..N=GS_ID) ---\r\n");
    for rb in &st.region_bindings {
        let label = if rb.assoc_server == 0 {
            "0 (DISABLED / UNLOADED)".to_string()
        } else {
            format!("GS #{}", rb.assoc_server)
        };
        s.push_str(&format!(
            "  {:<22} => {:<24} ({} regions)\r\n",
            rb.area_name, label, rb.region_count
        ));
    }

    if !st.recent_gold_alerts.is_empty() {
        s.push_str("\r\n--- RECENT GOLD OBSERVER ALERTS ---\r\n");
        for g in st.recent_gold_alerts.iter().rev().take(10) {
            s.push_str(&format!(
                "  [{}] {} Char={}({}) delta={:+} bal={} ({})\r\n",
                g.timestamp_utc, g.gs_node_id, g.char_name, g.char_id, g.delta_gold, g.new_balance, g.reason
            ));
        }
    }
    s
}
