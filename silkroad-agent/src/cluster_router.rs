//! Joymax AgentServer edge duties:
//! - Traffic Flood Filter (`traffic_filter_packet_count` / `traffic_filter_check_perid`)
//! - Live `RegionId -> GameServer` routing table synchronized from `silkroad-shard`
//! - Seamless Cross-GS session handoff state tracking (keeps client TCP alive across GS transfers)
//! - Live background cluster link to `silkroad-shard` (Heartbeats, Global Notices, Inspection, Shutdown).

#![allow(dead_code)]

use crate::comp::monster::Monster;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::management::ShutdownRequest;
use bevy::prelude::*;
use serde::Deserialize;
use silkroad_cluster_proto::config::TrafficFilterConfig;
use silkroad_cluster_proto::transport::{client_handshake, read_frame, write_frame};
use silkroad_cluster_proto::{resolve_route, ClusterFrame, NodeKind, NodeMetrics, RouteEntry};
use silkroad_protocol::chat::{ChatSource, ChatUpdate};
use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::net::TcpStream;
use tracing::{info, warn};

#[derive(Debug, Clone)]
pub struct ClientTrafficLimiter {
    window_start: Instant,
    packet_count: u32,
}

impl ClientTrafficLimiter {
    pub fn new() -> Self {
        Self {
            window_start: Instant::now(),
            packet_count: 0,
        }
    }

    /// Returns `true` if packet is permitted, `false` if client exceeded flood threshold.
    pub fn allow_packet(&mut self, cfg: &TrafficFilterConfig) -> bool {
        if !cfg.enabled {
            return true;
        }
        let window = Duration::from_secs(cfg.window_secs.max(1));
        if self.window_start.elapsed() >= window {
            self.window_start = Instant::now();
            self.packet_count = 0;
        }
        self.packet_count = self.packet_count.saturating_add(1);
        self.packet_count <= cfg.max_packets_per_window
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentSessionPhase {
    Handshake,
    CharacterLobby,
    SecondaryPasswordGate,
    EnteringWorld,
    InWorld,
    TransferringGameServer,
}

#[derive(Debug, Default)]
pub struct AgentClusterRouter {
    routes: Vec<RouteEntry>,
    inspection_mode: bool,
    session_gs: HashMap<u64, String>,
}

impl AgentClusterRouter {
    pub fn apply_routing_sync(&mut self, inspection_mode: bool, routes: Vec<RouteEntry>) {
        self.inspection_mode = inspection_mode;
        self.routes = routes;
    }

    pub fn set_inspection_mode(&mut self, enabled: bool) {
        self.inspection_mode = enabled;
    }

    pub fn is_inspection_mode(&self) -> bool {
        self.inspection_mode
    }

    pub fn resolve_gameserver_for_region(&self, region_id: u16) -> Option<(String, SocketAddr)> {
        resolve_route(&self.routes, region_id)
            .map(|r| (r.gs_node_id.clone(), r.gs_ingress_addr))
    }

    pub fn bind_session(&mut self, session_id: u64, gs_node_id: String) {
        self.session_gs.insert(session_id, gs_node_id);
    }

    pub fn current_gameserver(&self, session_id: u64) -> Option<&str> {
        self.session_gs.get(&session_id).map(String::as_str)
    }

    pub fn unbind_session(&mut self, session_id: u64) {
        self.session_gs.remove(&session_id);
    }
}

#[derive(Debug, Clone, Deserialize)]
struct ShardTomlHint {
    #[serde(default = "default_shard_addr")]
    cluster_listen_addr: String,
    #[serde(default = "default_cluster_secret")]
    cluster_secret: String,
}

fn default_shard_addr() -> String {
    "127.0.0.1:15890".to_string()
}

fn default_cluster_secret() -> String {
    "CHANGE_ME_CLUSTER_SECRET".to_string()
}

#[derive(Debug, Clone)]
pub struct ClusterBridgeConfig {
    pub shard_addr: String,
    pub cluster_secret: String,
    pub node_id: String,
}

impl ClusterBridgeConfig {
    pub fn load_default(server_id: u16) -> Self {
        let mut shard_addr = default_shard_addr();
        let mut cluster_secret = default_cluster_secret();
        if let Ok(cfg) = config::Config::builder()
            .add_source(config::File::with_name("configs/cluster/shard").required(false))
            .build()
        {
            if let Ok(parsed) = cfg.try_deserialize::<ShardTomlHint>() {
                shard_addr = parsed.cluster_listen_addr;
                cluster_secret = parsed.cluster_secret;
            }
        }
        if let Ok(addr) = std::env::var("SR_SHARD_ADDR") {
            if !addr.trim().is_empty() {
                shard_addr = addr;
            }
        }
        if let Ok(sec) = std::env::var("SR_CLUSTER_SECRET") {
            if !sec.trim().is_empty() {
                cluster_secret = sec;
            }
        }
        Self {
            shard_addr,
            cluster_secret,
            node_id: format!("agent-{server_id}"),
        }
    }
}

#[derive(Resource, Clone)]
pub struct AgentClusterBridge {
    pub router: Arc<Mutex<AgentClusterRouter>>,
    pub pending_notices: Arc<Mutex<VecDeque<String>>>,
    pub online_players: Arc<AtomicU32>,
    pub active_monsters: Arc<AtomicU32>,
    pub connected: Arc<AtomicBool>,
}

impl Default for AgentClusterBridge {
    fn default() -> Self {
        Self {
            router: Arc::new(Mutex::new(AgentClusterRouter::default())),
            pending_notices: Arc::new(Mutex::new(VecDeque::new())),
            online_players: Arc::new(AtomicU32::new(0)),
            active_monsters: Arc::new(AtomicU32::new(0)),
            connected: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl AgentClusterBridge {
    /// Spawns a resilient background task connecting `silkroad-agent` to `silkroad-shard`.
    /// If `silkroad-shard` is not running yet, logs once and retries cleanly every 5 seconds.
    pub fn spawn_shard_link(
        &self,
        runtime: &tokio::runtime::Runtime,
        cfg: ClusterBridgeConfig,
        service_addr: SocketAddr,
        shutdown: ShutdownRequest,
    ) {
        let bridge = self.clone();
        runtime.spawn(async move {
            let mut logged_offline = false;
            let mut nonce: u64 = 1;
            loop {
                if shutdown.requested() {
                    break;
                }
                match TcpStream::connect(&cfg.shard_addr).await {
                    Ok(mut stream) => {
                        logged_offline = false;
                        nonce = nonce.wrapping_add(1);
                        match client_handshake(
                            &mut stream,
                            &cfg.cluster_secret,
                            NodeKind::Agent,
                            &cfg.node_id,
                            nonce,
                        )
                        .await
                        {
                            Ok((shard_id, shard_name, inspection_mode)) => {
                                info!(
                                    shard_id,
                                    shard_name = %shard_name,
                                    inspection_mode,
                                    node_id = %cfg.node_id,
                                    "Connected to silkroad-shard cluster"
                                );
                                bridge.connected.store(true, Ordering::Release);
                                if let Ok(mut router) = bridge.router.lock() {
                                    router.set_inspection_mode(inspection_mode);
                                }
                                let reg = ClusterFrame::RegisterNode {
                                    node_kind: NodeKind::Agent,
                                    node_id: cfg.node_id.clone(),
                                    gs_id: 0,
                                    service_addr,
                                    assignment: None,
                                };
                                if write_frame(&mut stream, &reg).await.is_err() {
                                    bridge.connected.store(false, Ordering::Release);
                                    tokio::time::sleep(Duration::from_secs(3)).await;
                                    continue;
                                }

                                let mut hb = tokio::time::interval(Duration::from_secs(1));
                                hb.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                                loop {
                                    if shutdown.requested() {
                                        return;
                                    }
                                    tokio::select! {
                                        _ = hb.tick() => {
                                            let frame = ClusterFrame::Heartbeat {
                                                node_id: cfg.node_id.clone(),
                                                metrics: NodeMetrics {
                                                    online_players: bridge.online_players.load(Ordering::Relaxed),
                                                    active_monsters: bridge.active_monsters.load(Ordering::Relaxed),
                                                    ..Default::default()
                                                },
                                            };
                                            if write_frame(&mut stream, &frame).await.is_err() {
                                                break;
                                            }
                                        }
                                        res = read_frame(&mut stream) => {
                                            match res {
                                                Ok(ClusterFrame::RoutingTableSync { inspection_mode, routes }) => {
                                                    info!(routes = routes.len(), inspection_mode, "Cluster routing table updated");
                                                    if let Ok(mut router) = bridge.router.lock() {
                                                        router.apply_routing_sync(inspection_mode, routes);
                                                    }
                                                }
                                                Ok(ClusterFrame::SetInspectionMode { enabled }) => {
                                                    info!(enabled, "Cluster inspection mode updated via SMC");
                                                    if let Ok(mut router) = bridge.router.lock() {
                                                        router.set_inspection_mode(enabled);
                                                    }
                                                }
                                                Ok(ClusterFrame::GlobalNotice { message }) => {
                                                    if let Some(text) = notice_text(&message) {
                                                        if let Ok(mut q) = bridge.pending_notices.lock() {
                                                            if q.len() < 32 {
                                                                q.push_back(text.to_owned());
                                                            }
                                                        }
                                                    }
                                                }
                                                Ok(ClusterFrame::GracefulShutdown { reason }) => {
                                                    warn!(reason = %reason, "Graceful shutdown requested by silkroad-shard / SMC");
                                                    shutdown.request();
                                                    return;
                                                }
                                                Ok(_) => {}
                                                Err(e) => {
                                                    warn!(error = %e, "Disconnected from silkroad-shard; will reconnect");
                                                    break;
                                                }
                                            }
                                        }
                                    }
                                }
                                bridge.connected.store(false, Ordering::Release);
                            }
                            Err(e) => {
                                warn!(error = %e, "silkroad-shard cluster handshake failed");
                            }
                        }
                    }
                    Err(_) => {
                        if !logged_offline {
                            info!(
                                shard_addr = %cfg.shard_addr,
                                "silkroad-shard not running (standalone mode active; retrying in background)"
                            );
                            logged_offline = true;
                        }
                    }
                }
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        });
    }
}

fn notice_text(message: &str) -> Option<&str> {
    let text = message.trim();
    (!text.is_empty() && text.len() <= 240 && !message.chars().any(char::is_control)).then_some(text)
}

#[test]
fn notices_are_bounded_single_lines() {
    assert_eq!(notice_text("  Town is open  "), Some("Town is open"));
    assert!(notice_text(&"é".repeat(120)).is_some());
    for text in ["   ", "two\nlines", "bad\0text", &"é".repeat(121)] {
        assert!(notice_text(text).is_none());
    }
}

/// Bevy system: updates live cluster metrics and broadcasts SMC Global Notices to online players.
pub(crate) fn sync_cluster_metrics_and_notices(
    bridge: Res<AgentClusterBridge>,
    players: Query<&Client, With<Player>>,
    monsters: Query<(), With<Monster>>,
) {
    let player_count = players.iter().count() as u32;
    let monster_count = monsters.iter().count() as u32;
    bridge.online_players.store(player_count, Ordering::Relaxed);
    bridge.active_monsters.store(monster_count, Ordering::Relaxed);

    let mut notices = Vec::new();
    if let Ok(mut q) = bridge.pending_notices.lock() {
        while let Some(msg) = q.pop_front() {
            notices.push(msg);
        }
    }
    for msg in notices {
        info!(players = player_count, bytes = msg.len(), "3026 server notice broadcast");
        let packet = ChatUpdate::new(ChatSource::Notice, msg);
        for client in &players {
            client.send(packet.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use silkroad_cluster_proto::RegionAssignment;

    #[test]
    fn traffic_filter_blocks_flood_packets() {
        let cfg = TrafficFilterConfig {
            enabled: true,
            max_packets_per_window: 3,
            window_secs: 60,
            max_send_queue_depth: 1000,
            enforce_session_state_filter: true,
        };
        let mut lim = ClientTrafficLimiter::new();
        assert!(lim.allow_packet(&cfg));
        assert!(lim.allow_packet(&cfg));
        assert!(lim.allow_packet(&cfg));
        assert!(!lim.allow_packet(&cfg));
    }

    #[test]
    fn agent_router_handles_seamless_gs_handoff() {
        let mut router = AgentClusterRouter::default();
        router.apply_routing_sync(
            false,
            vec![
                RouteEntry {
                    gs_id: 1,
                    gs_node_id: "gs-1".into(),
                    gs_ingress_addr: "127.0.0.1:16001".parse().unwrap(),
                    assignment: RegionAssignment::All,
                },
                RouteEntry {
                    gs_id: 2,
                    gs_node_id: "gs-2".into(),
                    gs_ingress_addr: "127.0.0.1:16002".parse().unwrap(),
                    assignment: RegionAssignment::Explicit(vec![23687]),
                },
            ],
        );
        let (gs_start, _) = router.resolve_gameserver_for_region(25000).unwrap();
        assert_eq!(gs_start, "gs-1");
        router.bind_session(42, gs_start);

        let (gs_dest, _) = router.resolve_gameserver_for_region(23687).unwrap();
        assert_eq!(gs_dest, "gs-2");
        router.bind_session(42, gs_dest);
        assert_eq!(router.current_gameserver(42), Some("gs-2"));
    }
}
