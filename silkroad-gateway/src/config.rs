use config::{ConfigError, FileFormat};
use log::LevelFilter;
use serde::Deserialize;
use silkroad_cluster_proto::config::{LoginControlConfig, SecondaryPasswordConfig};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{ConnectOptions, PgPool};
use std::fmt::Debug;
use tracing::debug;

static DEFAULT_CONFIG: &str = include_str!("../conf/default.toml");

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "kebab-case")]
pub(crate) struct PatchConfig {
    pub(crate) remote_url: String,
    pub(crate) dir: String,
    pub(crate) expected_client_version: u32,
    pub(crate) minimum_client_version: u32,
    /// Trial a native launcher release locally before requiring it on public logins.
    #[serde(default)]
    pub(crate) loopback_only: bool,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "kebab-case")]
pub(crate) struct DbOptions {
    pub(crate) host: String,
    pub(crate) port: Option<u16>,
    pub(crate) user: String,
    pub(crate) password: String,
    pub(crate) database: String,
    pub(crate) max_connections: Option<u32>,
}

impl DbOptions {
    pub(crate) async fn create_pool(&self) -> Result<PgPool, sqlx::Error> {
        let mut options = PgPoolOptions::new();
        if let Some(max_conn) = &self.max_connections {
            options = options.max_connections(*max_conn);
        }

        debug!(username = ?self.user, host = ?self.host, database = ?self.database, "Connecting to db");

        let mut connect_options = PgConnectOptions::new()
            .username(&self.user)
            .password(&self.password)
            .host(&self.host)
            .database(&self.database)
            .log_statements(LevelFilter::Debug);
        // Without a port in the settings, PGPORT counts, then 5432.
        if let Some(port) = self.port {
            connect_options = connect_options.port(port);
        }

        options.connect_with(connect_options).await
    }
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "kebab-case")]
pub(crate) struct GatewayServerConfig {
    pub(crate) listen_port: Option<u16>,
    /// Optional unforwarded test listener on 127.0.0.1 only.
    pub(crate) local_test_port: Option<u16>,
    pub(crate) listen_address: Option<String>,
    pub(crate) patch: Option<PatchConfig>,
    pub(crate) database: DbOptions,
    pub(crate) news_cache_duration: Option<u64>,
    pub(crate) agent_healthcheck_interval: Option<u64>,
    pub(crate) farms: Option<Vec<String>>,
    /// Limits wrong passwords. See `LoginLimits`.
    #[serde(default)]
    pub(crate) login_control: LoginControlConfig,
    /// Limits wrong secondary passcodes.
    #[serde(default)]
    pub(crate) passcode_control: SecondaryPasswordConfig,
}

impl GatewayServerConfig {
    pub(crate) fn load() -> Result<Self, ConfigError> {
        config::Config::builder()
            .add_source(config::File::from_str(DEFAULT_CONFIG, FileFormat::Toml))
            .add_source(config::File::with_name("configs/gateway_server"))
            .add_source(config::Environment::with_prefix("SKRILLAX_GATEWAY").separator("_"))
            .build()
            .and_then(|c| c.try_deserialize())
    }
}

pub(crate) fn get_config() -> Result<GatewayServerConfig, ConfigError> {
    GatewayServerConfig::load()
}
