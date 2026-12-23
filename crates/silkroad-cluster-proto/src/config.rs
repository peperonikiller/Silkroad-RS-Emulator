use serde::{Deserialize, Serialize};

/// Placeholder used by `Default` configurations. [`check_secret`] refuses it.
pub const DEFAULT_CLUSTER_SECRET: &str = "CHANGE_ME_CLUSTER_SECRET";
pub const DEFAULT_ADMIN_TOKEN: &str = "CHANGE_ME_ADMIN_TOKEN";

/// Refuses secrets that are empty, a built-in default or an unfilled template
/// value. The message never contains the secret itself.
pub fn check_secret(name: &str, value: &str) -> Result<(), String> {
    let value = value.trim();
    let problem = if value.is_empty() {
        "is missing"
    } else if value.to_ascii_uppercase().starts_with("CHANGE_ME") {
        "is still the built-in default"
    } else if value.starts_with("__") && value.ends_with("__") {
        "is still the template placeholder"
    } else {
        return Ok(());
    };
    Err(format!(
        "{name} {problem}. Set your own random value, or run python tools/setup_local.py on a fresh clone"
    ))
}

#[cfg(test)]
mod secret_tests {
    use super::*;

    #[test]
    fn missing_and_built_in_secrets_are_refused() {
        for bad in ["", "  ", DEFAULT_CLUSTER_SECRET, DEFAULT_ADMIN_TOKEN, "change_me", "__CLUSTER_SECRET__"] {
            assert!(check_secret("cluster_secret", bad).is_err(), "{bad:?}");
        }
        assert!(check_secret("cluster_secret", "2f1c9a77d0b3").is_ok());
    }
}

/// Modernized operational knobs inspired by Joymax Server.cfg & Schedule.cfg
/// (obsolete 2005 Captcha/HackShield/XTrap/GameGuard keys intentionally excluded).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LoginControlConfig {
    pub enabled: bool,
    pub max_account_attempts: u32,
    pub account_window_secs: u64,
    pub account_penalty_secs: u64,
    pub max_ip_attempts: u32,
    pub ip_window_secs: u64,
    pub ip_penalty_secs: u64,
    pub max_connections_per_ip: u32,
}

impl Default for LoginControlConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max_account_attempts: 6,
            account_window_secs: 60,
            account_penalty_secs: 600,
            max_ip_attempts: 12,
            ip_window_secs: 60,
            ip_penalty_secs: 600,
            max_connections_per_ip: 4,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SecondaryPasswordConfig {
    pub enabled: bool,
    pub max_attempts: u32,
    pub lockout_minutes: u32,
}

impl Default for SecondaryPasswordConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max_attempts: 6,
            lockout_minutes: 60,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrafficFilterConfig {
    pub enabled: bool,
    /// Equivalent to Joymax `traffic_filter_packet_count`.
    pub max_packets_per_window: u32,
    /// Equivalent to Joymax `traffic_filter_check_perid` (60s default).
    pub window_secs: u64,
    /// Equivalent to Joymax `MaxSendQueDepth` (protects Agent RAM against slow clients).
    pub max_send_queue_depth: usize,
    /// Equivalent to Joymax `MSGID_VALIDATOR_BLOCK`.
    pub enforce_session_state_filter: bool,
}

impl Default for TrafficFilterConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max_packets_per_window: 1000,
            window_secs: 60,
            max_send_queue_depth: 1000,
            enforce_session_state_filter: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameplayRatesConfig {
    pub exp_ratio: f32,
    pub party_exp_ratio: f32,
    pub sp_exp_ratio: f32,
    pub drop_item_ratio: f32,
    pub drop_gold_ratio: f32,
    pub job_exp_ratio: f32,
    pub job_gold_ratio: f32,
    pub hwan_gain_factor: f32,
    pub enchant_success_ratio: u32,
    pub consignment_register_fee_pct: u8,
    pub consignment_sell_fee_pct: u8,
}

impl Default for GameplayRatesConfig {
    fn default() -> Self {
        Self {
            exp_ratio: 1.0,
            party_exp_ratio: 1.0,
            sp_exp_ratio: 1.0,
            drop_item_ratio: 1.0,
            drop_gold_ratio: 1.0,
            job_exp_ratio: 1.0,
            job_gold_ratio: 1.0,
            hwan_gain_factor: 1.0,
            enchant_success_ratio: 30,
            consignment_register_fee_pct: 1,
            consignment_sell_fee_pct: 3,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoldObserverConfig {
    pub enabled: bool,
    /// Equivalent to Joymax `GoldCompare_Offset` / `GoldObserver.cfg`.
    pub alert_delta_threshold: u64,
}

impl Default for GoldObserverConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            alert_delta_threshold: 1_000_000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerfBudgetConfig {
    /// Target tick interval in milliseconds (e.g. 50ms = 20 Hz simulation tick).
    pub tick_interval_ms: u64,
    /// Equivalent to Joymax `TriggeringPerformanceLogElapse_MainLoop` (ms).
    pub slow_tick_warn_ms: u64,
    /// Equivalent to Joymax `OverlapJob_Local_LogLimit` (ms).
    pub slow_db_job_warn_ms: u64,
    /// Heartbeat reporting interval to silkroad-shard.
    pub heartbeat_interval_secs: u64,
}

impl Default for PerfBudgetConfig {
    fn default() -> Self {
        Self {
            tick_interval_ms: 50,
            slow_tick_warn_ms: 10,
            slow_db_job_warn_ms: 100,
            heartbeat_interval_secs: 1,
        }
    }
}
