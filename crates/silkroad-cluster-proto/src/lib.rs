pub mod config;
pub mod login_control;
pub mod region_bind;
pub mod transport;

use serde::{Deserialize, Serialize};
use std::net::SocketAddr;

/// Current wire version of the internal Joymax-style cluster protocol.
pub const CLUSTER_PROTO_VERSION: u16 = 1;

/// Hard upper bound for a single internal cluster frame (4 MiB).
pub const MAX_CLUSTER_FRAME_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NodeKind {
    Gateway,
    Agent,
    Shard,
    GameServer,
    SmcAdmin,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RegionAssignment {
    /// Handle all regions (ideal for local dev with a single GameServer).
    All,
    /// Handle only the explicitly listed Silkroad RegionIDs (multi-GS scaling).
    Explicit(Vec<u16>),
}

impl RegionAssignment {
    pub fn owns(&self, region_id: u16) -> bool {
        match self {
            RegionAssignment::All => true,
            RegionAssignment::Explicit(list) => list.contains(&region_id),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum IdBlockKind {
    UniqueEntityId,
    ItemSerial64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NodeMetrics {
    pub online_players: u32,
    pub active_monsters: u32,
    pub active_ai_players: u32,
    pub avg_tick_us: u64,
    pub p95_tick_us: u64,
    pub max_tick_us: u64,
    pub slow_tick_count: u64,
    pub ram_mb: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteEntry {
    /// Numeric Joymax GameServer ID (1, 2, 3, ... matching `_RefRegionBindAssocServer.AssocServer`).
    pub gs_id: u16,
    pub gs_node_id: String,
    pub gs_ingress_addr: SocketAddr,
    pub assignment: RegionAssignment,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferTarget {
    pub target_gs_node_id: String,
    pub target_gs_addr: SocketAddr,
    pub region_id: u16,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub layer_id: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartyMatchListing {
    pub match_id: u32,
    pub party_id: u32,
    pub leader_char_id: u32,
    pub leader_name: String,
    pub race: u8,
    pub party_type: u8,
    pub purpose: u8,
    pub min_level: u8,
    pub max_level: u8,
    pub title: String,
    pub member_count: u8,
    pub max_members: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoldAlertRecord {
    pub timestamp_utc: String,
    pub gs_node_id: String,
    pub char_id: u32,
    pub char_name: String,
    pub delta_gold: i64,
    pub new_balance: u64,
    pub reason: String,
}

/// Authoritative message envelope exchanged across Gateway, Agent, Shard, and GameServer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ClusterFrame {
    // --- Handshake & Authentication ---
    Hello {
        proto_version: u16,
        node_kind: NodeKind,
        node_id: String,
        nonce: u64,
        hmac_hex: String,
    },
    Welcome {
        shard_id: u16,
        shard_name: String,
        inspection_mode: bool,
    },
    AuthRejected {
        reason: String,
    },

    // --- Cluster Registration, Heartbeats & Region Routing ---
    RegisterNode {
        node_kind: NodeKind,
        node_id: String,
        /// Numeric GameServer ID (`1..=N` for GameServer; `0` for Gateway/Agent/Shard).
        gs_id: u16,
        /// For GameServer: internal address Agents connect to; for Agent/GW: public address.
        service_addr: SocketAddr,
        assignment: Option<RegionAssignment>,
    },
    NodeRegistered {
        accepted: bool,
        message: String,
    },
    /// Sent by silkroad-shard to a GameServer on registration with its exact enabled areas & regions
    /// derived from `_RefRegionBindAssocServer` (`0 = disabled/unloaded`, `gs_id = owned`).
    AssignedRegions {
        gs_id: u16,
        area_names: Vec<String>,
        region_ids: Vec<u16>,
    },
    Heartbeat {
        node_id: String,
        metrics: NodeMetrics,
    },
    RoutingTableSync {
        inspection_mode: bool,
        routes: Vec<RouteEntry>,
    },

    // --- Disjoint Global ID Allocation (Zero Collisions Across GS1..GSN) ---
    AllocateIdBlock {
        kind: IdBlockKind,
        count: u64,
    },
    IdBlockGranted {
        kind: IdBlockKind,
        start_inclusive: u64,
        end_exclusive: u64,
    },

    // --- Agent <-> GameServer Routed Session & Packet Framing ---
    SessionEnterWorld {
        session_id: u64,
        account_id: u32,
        char_id: u32,
        char_name: String,
        region_id: u16,
        is_transfer: bool,
    },
    SessionLeaveWorld {
        session_id: u64,
        char_id: u32,
        reason: String,
    },
    /// Raw iSRO v1.696 client gameplay frame forwarded by Agent -> GameServer.
    ClientToGame {
        session_id: u64,
        char_id: u32,
        opcode: u16,
        encrypted: bool,
        payload: Vec<u8>,
    },
    /// Raw iSRO v1.696 server frame emitted by GameServer -> Agent -> single Client.
    GameToClient {
        session_id: u64,
        opcode: u16,
        encrypted: bool,
        payload: Vec<u8>,
    },
    /// Zero-duplication AOI broadcast from GameServer -> Agent -> N Clients.
    GameToClientBatch {
        session_ids: Vec<u64>,
        opcode: u16,
        encrypted: bool,
        payload: Vec<u8>,
    },
    /// Initiated by GameServer when a player crosses a region boundary or teleports to another GS.
    TransferSession {
        session_id: u64,
        char_id: u32,
        target: TransferTarget,
    },
    TransferAck {
        session_id: u64,
        char_id: u32,
        accepted: bool,
    },

    // --- Global Social, Chat & PartyMatch (Owned by silkroad-shard) ---
    PartyMatchRegister {
        listing: PartyMatchListing,
    },
    PartyMatchDelete {
        match_id: u32,
        leader_char_id: u32,
    },
    PartyMatchListRequest {
        request_id: u64,
        session_id: u64,
    },
    PartyMatchListResponse {
        request_id: u64,
        session_id: u64,
        listings: Vec<PartyMatchListing>,
    },
    GlobalNotice {
        message: String,
    },
    WhisperRoute {
        from_char_name: String,
        to_char_name: String,
        message: String,
    },

    // --- Economy Telemetry & Lifecycle ---
    GoldAlert(GoldAlertRecord),
    SetInspectionMode {
        enabled: bool,
    },
    KickPlayer {
        char_id: u32,
        reason: String,
    },
    GracefulShutdown {
        reason: String,
    },
}

/// Resolve which GameServer owns `region_id`: explicit match takes priority over wildcard `All`.
pub fn resolve_route<'a>(routes: &'a [RouteEntry], region_id: u16) -> Option<&'a RouteEntry> {
    if let Some(exact) = routes.iter().find(|r| match &r.assignment {
        RegionAssignment::Explicit(list) => list.contains(&region_id),
        RegionAssignment::All => false,
    }) {
        return Some(exact);
    }
    routes
        .iter()
        .find(|r| matches!(r.assignment, RegionAssignment::All))
}
