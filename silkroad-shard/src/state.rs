use chrono::Utc;
use serde::{Deserialize, Serialize};
use silkroad_cluster_proto::config::{check_secret, GoldObserverConfig, DEFAULT_ADMIN_TOKEN, DEFAULT_CLUSTER_SECRET};
use silkroad_cluster_proto::region_bind::{
    AreaBindingStatus, RegionBindAssocTable, RegionBindConfigFile,
};
use silkroad_cluster_proto::{
    ClusterFrame, GoldAlertRecord, IdBlockKind, NodeKind, NodeMetrics, PartyMatchListing,
    RegionAssignment, RouteEntry,
};
use sqlx::PgPool;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::net::SocketAddr;
use std::path::Path;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use tokio::sync::{mpsc, RwLock};
use tracing::{info, warn};

const MAX_GOLD_ALERTS: usize = 500;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShardConfig {
    pub shard_id: u16,
    pub shard_name: String,
    pub cluster_listen_addr: SocketAddr,
    /// MUST stay on 127.0.0.1 or a private WireGuard/Tailscale interface for Windows SMC security.
    pub admin_listen_addr: SocketAddr,
    pub cluster_secret: String,
    pub admin_token: String,
    #[serde(default)]
    pub database_url: Option<String>,
    pub gold_observer: GoldObserverConfig,
}

impl Default for ShardConfig {
    fn default() -> Self {
        Self {
            shard_id: 64,
            shard_name: "ISRO_1696".to_string(),
            cluster_listen_addr: "127.0.0.1:15890".parse().unwrap(),
            admin_listen_addr: "127.0.0.1:15900".parse().unwrap(),
            cluster_secret: DEFAULT_CLUSTER_SECRET.to_string(),
            admin_token: DEFAULT_ADMIN_TOKEN.to_string(),
            database_url: None,
            gold_observer: GoldObserverConfig::default(),
        }
    }
}

impl ShardConfig {
    /// Reads the settings and refuses secrets that anyone could know.
    pub fn load(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path).map_err(|error| {
            format!(
                "Cannot read the shard settings {}: {error}. Run python tools/setup_local.py on a fresh clone, \
                 or set SILKROAD_SHARD_CONFIG",
                path.display()
            )
        })?;
        // The full TOML error quotes the line, which could hold a secret.
        let config: Self = toml::from_str(&raw)
            .map_err(|error| format!("Invalid shard settings {}: {}", path.display(), error.message()))?;
        check_secret("cluster_secret", &config.cluster_secret)
            .and_then(|()| check_secret("admin_token", &config.admin_token))
            .map_err(|error| format!("Invalid shard settings {}: {error}", path.display()))?;
        Ok(config)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct NodeSnapshot {
    pub node_id: String,
    pub node_kind: NodeKind,
    /// Numeric Joymax GameServer ID (`1..=N` for GameServers, `0` for Agent/Gateway/Shard).
    pub gs_id: u16,
    pub service_addr: SocketAddr,
    pub assignment: Option<RegionAssignment>,
    pub metrics: NodeMetrics,
    pub last_seen_utc: String,
}

#[derive(Debug)]
pub struct ConnectedNode {
    pub snapshot: NodeSnapshot,
    pub tx: mpsc::UnboundedSender<ClusterFrame>,
}

#[derive(Debug, Default)]
pub struct ShardInner {
    pub inspection_mode: bool,
    pub nodes: HashMap<String, ConnectedNode>,
    pub region_bindings: RegionBindAssocTable,
    pub party_matches: BTreeMap<u32, PartyMatchListing>,
    pub gold_alerts: VecDeque<GoldAlertRecord>,
}

pub struct ShardState {
    pub config: ShardConfig,
    pub inner: RwLock<ShardInner>,
    pub db: Option<PgPool>,
    next_unique_id: AtomicU64,
    next_item_serial: AtomicU64,
    next_party_match_id: AtomicU32,
}

impl ShardState {
    pub fn new(config: ShardConfig) -> Arc<Self> {
        Self::with_db(config, None)
    }

    pub fn with_db(config: ShardConfig, db: Option<PgPool>) -> Arc<Self> {
        Arc::new(Self {
            config,
            inner: RwLock::new(ShardInner::default()),
            db,
            next_unique_id: AtomicU64::new(100_000),
            next_item_serial: AtomicU64::new(1_000_000),
            next_party_match_id: AtomicU32::new(1),
        })
    }

    pub fn allocate_id_block(&self, kind: IdBlockKind, count: u64) -> (u64, u64) {
        let clamped = count.clamp(1, 100_000);
        let start = match kind {
            IdBlockKind::UniqueEntityId => self.next_unique_id.fetch_add(clamped, Ordering::Relaxed),
            IdBlockKind::ItemSerial64 => self.next_item_serial.fetch_add(clamped, Ordering::Relaxed),
        };
        (start, start + clamped)
    }

    pub async fn load_region_bindings(&self, cfg: &RegionBindConfigFile) {
        let mut inner = self.inner.write().await;
        inner.region_bindings = RegionBindAssocTable::from_config(cfg);
    }

    pub async fn set_area_binding(&self, area_name: String, assoc_server: u16) -> Vec<AreaBindingStatus> {
        let (summary, sync) = {
            let mut inner = self.inner.write().await;
            inner.region_bindings.set_area_binding(area_name, assoc_server);
            (inner.region_bindings.area_summary(), Self::build_routing_sync(&inner))
        };
        self.broadcast_to_kinds(&[NodeKind::Agent, NodeKind::Gateway, NodeKind::GameServer], sync)
            .await;
        summary
    }

    pub async fn register_node(
        &self,
        node_kind: NodeKind,
        node_id: String,
        gs_id: u16,
        service_addr: SocketAddr,
        assignment: Option<RegionAssignment>,
        tx: mpsc::UnboundedSender<ClusterFrame>,
    ) {
        let (assigned_frame, routes_sync) = {
            let mut inner = self.inner.write().await;
            let effective_assignment = if node_kind == NodeKind::GameServer && gs_id > 0 {
                let bound_regions: Vec<u16> = inner
                    .region_bindings
                    .regions_for_gs(gs_id)
                    .into_iter()
                    .collect();
                if !bound_regions.is_empty() {
                    Some(RegionAssignment::Explicit(bound_regions))
                } else {
                    assignment
                }
            } else {
                assignment
            };

            let assigned = if node_kind == NodeKind::GameServer && gs_id > 0 {
                let mut rids: Vec<u16> = inner
                    .region_bindings
                    .regions_for_gs(gs_id)
                    .into_iter()
                    .collect();
                rids.sort_unstable();
                Some(ClusterFrame::AssignedRegions {
                    gs_id,
                    area_names: inner.region_bindings.areas_for_gs(gs_id),
                    region_ids: rids,
                })
            } else {
                None
            };

            inner.nodes.insert(
                node_id.clone(),
                ConnectedNode {
                    snapshot: NodeSnapshot {
                        node_id: node_id.clone(),
                        node_kind,
                        gs_id,
                        service_addr,
                        assignment: effective_assignment,
                        metrics: NodeMetrics::default(),
                        last_seen_utc: Utc::now().to_rfc3339(),
                    },
                    tx: tx.clone(),
                },
            );
            info!(%node_id, ?node_kind, gs_id, %service_addr, "Registered cluster node");
            (assigned, Self::build_routing_sync(&inner))
        };
        if let Some(frame) = assigned_frame {
            let _ = tx.send(frame);
        }
        self.broadcast_to_kinds(&[NodeKind::Agent, NodeKind::Gateway, NodeKind::GameServer], routes_sync)
            .await;
    }

    /// Removes the nodes that this connection registered. A node that has already
    /// reconnected belongs to its new connection and stays.
    pub async fn unregister_connection(&self, tx: &mpsc::UnboundedSender<ClusterFrame>) {
        let routes_sync = {
            let mut inner = self.inner.write().await;
            let before = inner.nodes.len();
            inner.nodes.retain(|node_id, node| {
                let gone = node.tx.same_channel(tx);
                if gone {
                    warn!(%node_id, "Cluster node disconnected and removed from routing table");
                }
                !gone
            });
            (inner.nodes.len() != before).then(|| Self::build_routing_sync(&inner))
        };
        if let Some(sync) = routes_sync {
            self.broadcast_to_kinds(&[NodeKind::Agent, NodeKind::Gateway, NodeKind::GameServer], sync)
                .await;
        }
    }

    pub async fn update_heartbeat(&self, node_id: &str, metrics: NodeMetrics) {
        let mut inner = self.inner.write().await;
        if let Some(node) = inner.nodes.get_mut(node_id) {
            node.snapshot.metrics = metrics;
            node.snapshot.last_seen_utc = Utc::now().to_rfc3339();
        }
    }

    pub async fn register_party_match(&self, mut listing: PartyMatchListing) -> PartyMatchListing {
        let mut inner = self.inner.write().await;
        if listing.match_id == 0 {
            listing.match_id = self.next_party_match_id.fetch_add(1, Ordering::Relaxed);
        }
        inner.party_matches.insert(listing.match_id, listing.clone());
        listing
    }

    pub async fn delete_party_match(&self, match_id: u32, leader_char_id: u32) -> bool {
        let mut inner = self.inner.write().await;
        if let Some(existing) = inner.party_matches.get(&match_id) {
            if existing.leader_char_id == leader_char_id {
                inner.party_matches.remove(&match_id);
                return true;
            }
        }
        false
    }

    pub async fn list_party_matches(&self) -> Vec<PartyMatchListing> {
        let inner = self.inner.read().await;
        inner.party_matches.values().cloned().collect()
    }

    pub async fn record_gold_alert(&self, alert: GoldAlertRecord) {
        if !self.config.gold_observer.enabled {
            return;
        }
        if alert.delta_gold.unsigned_abs() < self.config.gold_observer.alert_delta_threshold {
            return;
        }
        warn!(
            gs = %alert.gs_node_id,
            char_id = alert.char_id,
            char_name = %alert.char_name,
            delta = alert.delta_gold,
            balance = alert.new_balance,
            reason = %alert.reason,
            "GOLD OBSERVER ALERT"
        );
        let mut inner = self.inner.write().await;
        if inner.gold_alerts.len() >= MAX_GOLD_ALERTS {
            inner.gold_alerts.pop_front();
        }
        inner.gold_alerts.push_back(alert);
    }

    pub async fn set_inspection_mode(&self, enabled: bool) {
        let sync = {
            let mut inner = self.inner.write().await;
            inner.inspection_mode = enabled;
            Self::build_routing_sync(&inner)
        };
        self.broadcast_to_kinds(&[NodeKind::Gateway, NodeKind::Agent, NodeKind::GameServer], sync)
            .await;
    }

    pub async fn broadcast_notice(&self, message: String) -> usize {
        self.broadcast_to_kinds(
            &[NodeKind::Agent, NodeKind::GameServer],
            ClusterFrame::GlobalNotice { message },
        )
        .await
    }

    pub async fn broadcast_shutdown(&self, reason: String) -> usize {
        self.broadcast_to_kinds(
            &[NodeKind::Gateway, NodeKind::Agent, NodeKind::GameServer],
            ClusterFrame::GracefulShutdown { reason },
        )
        .await
    }

    pub async fn broadcast_to_kinds(&self, kinds: &[NodeKind], frame: ClusterFrame) -> usize {
        let inner = self.inner.read().await;
        let mut sent = 0usize;
        for node in inner.nodes.values() {
            if kinds.contains(&node.snapshot.node_kind) && node.tx.send(frame.clone()).is_ok() {
                sent += 1;
            }
        }
        sent
    }

    fn build_routing_sync(inner: &ShardInner) -> ClusterFrame {
        let mut routes: Vec<RouteEntry> = inner
            .nodes
            .values()
            .filter(|n| n.snapshot.node_kind == NodeKind::GameServer)
            .filter_map(|n| {
                n.snapshot.assignment.clone().map(|assignment| RouteEntry {
                    gs_id: n.snapshot.gs_id,
                    gs_node_id: n.snapshot.node_id.clone(),
                    gs_ingress_addr: n.snapshot.service_addr,
                    assignment,
                })
            })
            .collect();
        routes.sort_by_key(|a| a.gs_id);
        ClusterFrame::RoutingTableSync {
            inspection_mode: inner.inspection_mode,
            routes,
        }
    }
}
