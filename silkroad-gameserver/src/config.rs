use serde::{Deserialize, Serialize};
use silkroad_cluster_proto::config::{GameplayRatesConfig, PerfBudgetConfig};
use silkroad_cluster_proto::RegionAssignment;
use std::net::SocketAddr;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameServerConfig {
    /// Numeric Joymax GameServer ID (1, 2, 3, ... matching `_RefRegionBindAssocServer.AssocServer`).
    pub gs_id: u16,
    pub node_id: String,
    pub shard_addr: SocketAddr,
    pub agent_ingress_addr: SocketAddr,
    pub cluster_secret: String,
    pub owned_regions: RegionAssignment,
    pub ai_stagger_buckets: usize,
    pub rates: GameplayRatesConfig,
    pub perf: PerfBudgetConfig,
}

impl Default for GameServerConfig {
    fn default() -> Self {
        Self {
            gs_id: 1,
            node_id: "gs-1".to_string(),
            shard_addr: "127.0.0.1:15890".parse().unwrap(),
            agent_ingress_addr: "127.0.0.1:16001".parse().unwrap(),
            cluster_secret: "CHANGE_ME_CLUSTER_SECRET".to_string(),
            owned_regions: RegionAssignment::All,
            ai_stagger_buckets: 10,
            rates: GameplayRatesConfig::default(),
            perf: PerfBudgetConfig::default(),
        }
    }
}
