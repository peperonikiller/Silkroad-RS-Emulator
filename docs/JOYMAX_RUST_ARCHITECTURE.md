# JOYMAX-STYLE CLEAN-ROOM RUST ARCHITECTURE (`iSRO v1.696`)
## 4-Service Horizontally Scalable Architecture + Native Windows SMC + PostgreSQL

- **Target Client:** `iSRO v1.696` (Clean-Room Server Emulator — **zero legacy Joymax EXEs in runtime**)
- **Language / Runtime:** Rust (`tokio` async I/O + `sqlx` PostgreSQL + dedicated single-threaded / zone-sharded simulation loops)
- **Database:** PostgreSQL 16 (dirty-bit batched character persistence + immediate `BEGIN..COMMIT` item/gold/billing transactions)
- **Architectural References (Design & Algorithms Only — Wire Protocol Strictly `iSRO v1.696`):**
  - Joymax Multi-Server Topology & Ops Knobs: `ISROR-Rigid Original Files` (`Server.cfg`, `Schedule.cfg`, `GoldObserver.cfg`) & `reference/OpenSro`
  - Core GameServer Simulation Formulas, `3×3` AOI, Zero-PC Pruning, Combat/Skill/AI State Machines: `docs/REVERSE_ENGINEERING/PHASE_1A..1T`
  - NavMesh `.nvm` Collision & Two-Client Automated Spawn Tests: `reference/AegisCore-SRO/agent-server/navmeshv2`

---

## 1. High-Level Cluster Topology (4 Core Services + Secure Desktop SMC)

```mermaid
flowchart TB
    Client["iSRO v1.696 Client"]
    SMC["silkroad-smc\n(Native Windows Desktop App)\nLoopback / WireGuard VPN + mTLS"]

    subgraph Edge["Client-Facing Edge (Public Ports Only)"]
        GW["1. silkroad-gateway\n(Version, Shard List, Login,\nRate Limit, Admission Ticket)"]
        AG["2. silkroad-agent (1..M instances)\n(Client TCP, BlowFish/CRC, Fast Ping 0x2002,\nTraffic Flood Filter, SendQueue Limit,\nChar Lobby + Secondary Password,\nRegion -> GameServer Router & Handoff)"]
    end

    subgraph Internal["Authoritative Backend (Private Network / Loopback Only)"]
        SHARD["3. silkroad-shard (1 per Shard)\n(Cluster Registry, Region Routing Table,\nParty & PartyMatch, Guild/Union/Academy,\nGlobal/Whisper/Party/Guild Chat,\nBilling/ItemMall, Consignment,\nGlobal UniqueID/ItemSerial,\nGold Observer, Event Scheduler,\nPrivate Admin Control API)"]
        GS1["4a. silkroad-gameserver #1\n(e.g., all regions in Dev;\nJangan + Donwhang in Prod)"]
        GS2["4b. silkroad-gameserver #2\n(Hotan + Samarkand + Const)"]
        GSN["4c. silkroad-gameserver #N\n(Dungeons / Fortress / Events / AI Zones)"]
    end

    PG[("PostgreSQL 16\n(Accounts, Characters, Inventory,\nParty/Guild, Mall, Audit Logs)")]

    Client <-->|"Public TCP"| GW
    Client <-->|"Public TCP"| AG
    SMC <-->|"127.0.0.1 / WireGuard + mTLS + Token"| SHARD
    GW <-->|"silkroad-cluster-proto (Framed TCP)"| SHARD
    AG <-->|"silkroad-cluster-proto"| SHARD
    AG <-->|"silkroad-cluster-proto (Routed Frames)"| GS1
    AG <-->|"silkroad-cluster-proto (Routed Frames)"| GS2
    AG <-->|"silkroad-cluster-proto (Routed Frames)"| GSN
    GS1 <-->|"silkroad-cluster-proto"| SHARD
    GS2 <-->|"silkroad-cluster-proto"| SHARD
    GSN <-->|"silkroad-cluster-proto"| SHARD
    SHARD <--> PG
    GS1 <-->|"Async Sharded Pool"| PG
    GS2 <-->|"Async Sharded Pool"| PG
    GSN <-->|"Async Sharded Pool"| PG
```

### Legacy Joymax Services Explicitly Replaced
- **`Cert` (Certification):** Replaced by typed `TOML` configs + shared internal cluster auth token / mTLS.
- **`FarmManager` & `MachineManager`:** Replaced by OS service supervision (`systemd` / Docker Compose) + per-node heartbeats & metrics pushed to `silkroad-shard`.
- **`GlobalManager`:** Absorbed into `silkroad-gateway` + `silkroad-shard` + PostgreSQL `shards` table (scales to multiple shards later without an extra bottleneck process).
- **`Billing`:** Implemented as an atomic transactional module inside `silkroad-shard` (`SELECT ... FOR UPDATE`).
- **`DownloadServer`:** Optional future crate (`silkroad-download`) only if native `Silkroad.exe` in-client patching is needed in production.
- **`IBUV Captcha`:** Removed (obsolete in modern iSRO); replaced by **Secondary Password (`2nd Password`)** stored hashed (`argon2`) with brute-force lockouts in `silkroad-shard` / `silkroad-agent`.

---

## 2. Service Responsibilities & Ownership Boundaries

### 2.1 `silkroad-gateway`
- **Public Role:** Client version check (`v1.696`), patch/inspection status, live shard list & capacity (queried from `silkroad-shard`), credential login (`argon2` password verify), per-account & per-IP brute-force rate limiting (`LOGIN_CONTROL_*`), max concurrent connections per IP, `TcpPing` endpoint advertisement, and minting one-time IP-bound **Agent Admission Tickets** via `silkroad-shard`.

### 2.2 `silkroad-agent` (`1..M` Stateless/Thin Edge Proxies)
- **Public Role:** Owns client TCP sockets, BlowFish/Count/CRC8 framing (`skrillax-stream`), **instant `0x2002` Ping responses** (handled directly on Tokio async I/O without touching game ticks!), **Anti-Flood Traffic Filter** (`max_packets_per_window`), **Slow-Client Protection** (`max_send_queue_depth`), and **Session State Filter** (`Unauthenticated -> Lobby -> EnteringWorld -> InWorld -> Transferring`).
- **Character Lobby:** Validates admission ticket with `silkroad-shard`, enforces **Secondary Password**, and delegates character list/create/delete/select to `silkroad-shard` / PostgreSQL.
- **Region Routing & Seamless Cross-GS Handoff:**
  - Receives live `RegionId -> GameServerEndpoint` routing map from `silkroad-shard`.
  - Routes client gameplay packets to the owning `GameServer` wrapped in `ClientPacket { session_id, char_id, opcode, payload }`.
  - When a `GameServer` initiates `TransferPlayer { char_id, target_region, target_pos }` (e.g., Reverse Scroll, Teleport Gate, or walking across a GS region border), **`silkroad-agent` keeps the client TCP socket alive**, waits for old GS flush + new GS ready, swaps the session's target `GameServerId`, and streams the teleport seamlessly!

### 2.3 `silkroad-shard` (Global Shard Coordinator + Billing + Scheduler + Admin API)
- **Cluster Control Plane:** Tracks online `Gateway`, `Agent`, and `GameServer` nodes via `RegisterNode` + 1-second `Heartbeat { players, monsters, avg_tick_ms, p95_tick_ms, cpu_pct, ram_mb }`. Computes and broadcasts the authoritative `RegionRoutingTable` (`RegionId -> GameServerId`).
- **Global Gameplay Authority (Cross-GS):**
  - **Party & Party Matching:** Single authoritative registry (fixes party color/leader name/sync across all GameServers).
  - **Guild, Union, Guild Storage Locks & Academy:** Authoritative cross-GS membership, permissions, notices, and daily `MentorHonorRecordUpdate`.
  - **Global / Whisper / Party / Guild / Union / Notice Chat Router.**
  - **Billing / Item Mall & Consignment Market:** Atomic PostgreSQL Silk & Gold transactions.
  - **Global `UniqueID` & Monotonic 64-bit `ItemSerial` Allocator:** Allocates disjoint ID ranges (`blocks of 10,000`) to each `GameServer` so zero ID collisions ever occur across `GS1..GSN` without per-spawn roundtrips!
  - **Gold Observer (`GoldCompare_Offset`):** Logs & alerts SMC immediately on abnormal gold spikes/transfers.
  - **Event Scheduler (`schedule.toml`):** Cron/Daily/Weekly scheduler driving Special Goods Trading, Fortress War windows, Battle Arena, CTF, and Uniques.
- **Private Admin Control API (For Native Windows SMC):**
  - Binds **strictly to `127.0.0.1` or private WireGuard/Tailscale interface** (NEVER public `0.0.0.0`!).
  - Enforces **mTLS client certificate + signed Admin Token + RBAC + immutable Admin Audit Log**.

### 2.4 `silkroad-gameserver` (`1..N` Horizontally Scalable World Engines)
- **Config-Driven Region Ownership:** `owned_regions = ["all"]` in local dev (1 GS handles entire world); split by region list (`["jangan", "donwhang"]`, `["hotan", "alexandria"]`, `["dungeons"]`) in production with zero code changes.
- **High-Performance Simulation Core (Target `< 0.5 ms/tick`):**
  - **Spatial Partitioning (`PHASE_1O`):** Outdoor `CRgnTerrain` (`1920×1920`, `6×6` inline `320.0` blocks) + Dungeon `CRgnObject` (`RegionID & 0x8000 != 0`).
  - **`3×3` Complement-Diff AOI + Zero-PC Pruning:** Entities in blocks with zero observing PCs perform zero spawn/movement packet serialization!
  - **NavMesh v2 (`crates/silkroad-navmesh`):** Full `.nvm` terrain heightmap + static object collision + wall sliding + cell walkability (inspired by `AegisCore-SRO/navmeshv2` & `PHASE_1O`).
  - **Staggered Monster AI Buckets (`PHASE_1H`):** `CAIState` FSM (`Idle`, `Patrol`, `Aggro`, `Chase`, `Attack`, `Leash`, `ReturnToSpawn`, `Dead`) distributed across tick buckets (`e.g., 10 buckets @ 50ms tick -> 500ms AI cadence`) so `15,000+` monsters never spike a single frame!
  - **Combat, Stats & Skills (`PHASE_1D`, `1F.1`, `1G.1`):** 4-bucket derived stat DAG, authoritative damage formulas, `CRefSkill` execution, `SnowShield`, `CBadStatusMgr`, HP/Death pipeline.
  - **Async PostgreSQL Persistence (`PHASE_1P`):**
    - Dirty-bit batched character saves (`Position/HP/MP/EXP/SP`) every `N` seconds & on logout/handoff.
    - Immediate transactional PostgreSQL commits (`BEGIN ... COMMIT`) for items, gold, trade, stall, storage, and alchemy.
  - **Virtual AI Player Hook:** Because `silkroad-gameserver` consumes `ClusterFrame::ClientPacket { session_id, char_id, ... }`, simulated AI players can attach as virtual sessions directly over the internal bus with zero TCP overhead!
  - **Self-Telemetry (`PerformanceLogElapse_*`):** Records p50/p95/max tick latency and slow DB queries (>100ms) and streams them to `silkroad-shard` -> Windows SMC.

### 2.5 `silkroad-smc` (Native Windows Desktop Management App)
- Built in Rust (`egui` / `eframe` native Windows `.exe`, zero browser attack surface) connecting exclusively to `silkroad-shard`'s private Admin API over `127.0.0.1` or WireGuard VPN + mTLS.
- Features: Live node health & `ms/tick` graphs, player/monster counts per GameServer, Inspection Mode toggle, Global Notice, Player Search / Kick / Ban / Mute, Gold Observer alerts, Live Rate tuning, and Safe Graceful Shutdown.

---

## 3. Workspace Crate Layout (`D:\Projects\SR_Emulator\server\`)

```text
server/
├── crates/
│   ├── silkroad-cluster-proto/      # NEW: Binary framed internal protocol (GW/AG/Shard/GS/Admin)
│   ├── silkroad-base-protocol/      # Existing framing primitives
│   ├── silkroad-gateway-protocol/   # Existing v1.696 gateway codecs
│   ├── silkroad-protocol/           # Existing v1.696 gameplay codecs (preserved!)
│   ├── silkroad-definitions/        # Existing RegionId, TypeId, Rarity, Inventory enums
│   ├── silkroad-data/               # Existing PK2 reference loaders
│   ├── silkroad-game-base/          # Existing pos, stats, inventory, movement primitives
│   ├── silkroad-navmesh/            # UPGRADE: full .nvm height + object collision (navmeshv2)
│   ├── silkroad-loot/               # Existing compiled RON loot engine
│   ├── silkroad-agent-persistence/  # Existing PostgreSQL persistence (expand for Shard+GS)
│   ├── silkroad-rpc/                # Existing (gradually superseded by silkroad-cluster-proto)
│   └── skrillax-server/             # Existing server lifecycle utilities
├── silkroad-gateway/                # Service 1: Auth + Shard List + Login Rate Limit
├── silkroad-agent/                  # Service 2: Thin Proxy + Ping + Lobby + Region Router
├── silkroad-shard/                  # NEW Service 3: Global Social + Billing + Scheduler + Admin API
├── silkroad-gameserver/             # NEW Service 4: Scalable World Simulation (1..N instances)
├── silkroad-smc/                    # FUTURE Service 5: Native Windows Desktop Admin App
└── configs/
    ├── gateway.toml
    ├── agent.toml
    ├── shard.toml
    ├── gameserver.toml
    ├── gameplay.toml                # Hot-reloadable rates, caps, fees, gold observer
    └── schedule.toml                # Cron/Daily/Weekly Fortress/Arena/SpecialGoods schedules
```

---

## 4. Internal Cluster Protocol (`crates/silkroad-cluster-proto`)

All internal connections use **length-prefixed framed TCP (`[u32 len][bincode/postcard payload]`)** with a mandatory **Hello + Shared Secret HMAC handshake** (`ClusterHello` -> `ClusterWelcome`) before any message is accepted.

### Key Message Families
1. **Cluster Lifecycle:** `RegisterNode { node_kind, node_id, listen_addr, owned_regions }`, `NodeHeartbeat { online_players, active_monsters, avg_tick_us, p95_tick_us, ram_mb }`, `RoutingTableSync { routes: Vec<(RegionId, NodeId, SocketAddr)> }`, `AllocateIdBlock { kind, count } -> IdBlockGranted { start, end }`, `GracefulShutdown`.
2. **Auth & Admission (`Gateway <-> Shard <-> Agent`):** `IssueAdmissionTicket { account_id, client_ip, jid } -> TicketIssued { token, agent_addr }`, `RedeemTicket { token, client_ip } -> TicketValid { account_id, jid, has_secondary_password }`, `VerifySecondaryPassword`.
3. **Session & Gameplay Routing (`Agent <-> GameServer`):** `SessionEnterWorld { session_id, account_id, char_id, is_transfer }`, `SessionLeaveWorld { session_id, char_id, reason }`, `ClientToGame { session_id, char_id, opcode, payload }`, `GameToClient { session_id, opcode, payload }`, `GameToClientBatch { targets: Vec<SessionId>, opcode, payload }`, `TransferSession { session_id, char_id, target_gs, target_region, target_pos }`.
4. **Global Social & Economy (`GameServer / Agent <-> Shard`):** `PartyCommand / PartyEvent`, `PartyMatchCommand / PartyMatchSync`, `GuildCommand / GuildEvent`, `GlobalChat / WhisperChat / ServerNotice`, `BillingPurchaseRequest / Result`, `GoldAlertEvent`.

---

## 5. Phased Execution Plan (Zero Big-Bang Rewrite)

1. **Phase 1 — Cluster Backbone (NOW):**
   - Build `crates/silkroad-cluster-proto` (framed TCP transport, auth handshake, typed cluster messages, unit tests).
   - Create `silkroad-shard` (Node Registry, Region Routing Table, Ticket Issuer, ID Block Allocator, Private Admin API skeleton).
   - Create `silkroad-gameserver` (Region ownership config, `ClusterClient`, world simulation entry).
   - Refactor `silkroad-agent` into a clean proxy + fast Ping + Lobby + Region Router connecting to `silkroad-shard` & `silkroad-gameserver`, while keeping `v1.696` client login & gameplay working end-to-end.
2. **Phase 2 — `silkroad-navmesh` v2 + `3×3` Zero-PC AOI + Movement:**
   - Upgrade `crates/silkroad-navmesh` with full `.nvm` heightmap + static object collision + slide + dungeon support.
   - Implement `3×3` Complement-Diff AOI + Zero-PC Pruning + Two-Client automated spawn/despawn tests (fixes feet-sinking, Reverse Scroll landing, and entity sync).
3. **Phase 3 — Core Gameplay Systems (Ported from Verified RE Docs):**
   - Monster Spawner (`Hive/Nest`, authentic Giant/Party rules) + Staggered `CAIState` AI (fixes monster placement & ranged/desync attacks).
   - Party & PartyMatch moved cleanly into `silkroad-shard` (fixes green/white highlighting & leader name).
   - Stats DAG + Combat/Damage/Death + Skills/SnowShield/BadStatus + Inventory/Trade/Stall/Guild/Quests.
4. **Phase 4 — Native Windows SMC (`silkroad-smc`) + Multi-GS Handoff + AI Players Benchmark:**
   - Build the native Windows `egui` SMC client over private Admin API + test `2+` GameServers with seamless border/teleport handoff + benchmark `< 0.5 ms/tick` with simulated AI players.
