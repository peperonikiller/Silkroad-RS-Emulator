use serde::{Deserialize, Serialize};
use silkroad_cluster_proto::config::{check_secret, GameplayRatesConfig, PerfBudgetConfig, DEFAULT_CLUSTER_SECRET};
use silkroad_cluster_proto::RegionAssignment;
use std::net::SocketAddr;
use std::path::Path;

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

impl GameServerConfig {
    /// Reads the settings and refuses a cluster secret that anyone could know.
    pub fn load(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path).map_err(|error| {
            format!(
                "Cannot read the game server settings {}: {error}. Run python tools/setup_local.py on a fresh \
                 clone, or set SILKROAD_GAMESERVER_CONFIG",
                path.display()
            )
        })?;
        // The full TOML error quotes the line, which could hold the secret.
        let config: Self = toml::from_str(&raw)
            .map_err(|error| format!("Invalid game server settings {}: {}", path.display(), error.message()))?;
        check_secret("cluster_secret", &config.cluster_secret)
            .map_err(|error| format!("Invalid game server settings {}: {error}", path.display()))?;
        Ok(config)
    }
}

impl Default for GameServerConfig {
    fn default() -> Self {
        Self {
            gs_id: 1,
            node_id: "gs-1".to_string(),
            shard_addr: "127.0.0.1:15890".parse().unwrap(),
            agent_ingress_addr: "127.0.0.1:16001".parse().unwrap(),
            cluster_secret: DEFAULT_CLUSTER_SECRET.to_string(),
            owned_regions: RegionAssignment::All,
            ai_stagger_buckets: 10,
            rates: GameplayRatesConfig::default(),
            perf: PerfBudgetConfig::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_default_secret_stops_the_start() {
        let path = std::env::temp_dir().join(format!("silkroad-gameserver-config-{}.toml", std::process::id()));
        for template in [
            include_str!("../../config-templates/cluster/gameserver_1.toml"),
            include_str!("../../config-templates/cluster/gameserver_2.toml"),
        ] {
            std::fs::write(&path, template.replace("__CLUSTER_SECRET__", "a1b2c3d4e5f6")).unwrap();
            assert_eq!(GameServerConfig::load(&path).unwrap().cluster_secret, "a1b2c3d4e5f6");
            for bad in ["", DEFAULT_CLUSTER_SECRET, "__CLUSTER_SECRET__"] {
                std::fs::write(&path, template.replace("__CLUSTER_SECRET__", bad)).unwrap();
                assert!(GameServerConfig::load(&path).unwrap_err().contains("cluster_secret"));
            }
        }
        std::fs::remove_file(&path).unwrap();
        assert!(GameServerConfig::load(&path).unwrap_err().contains("Cannot read"));
    }
}
