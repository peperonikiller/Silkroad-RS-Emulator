# Silkroad RS Emulator

> [!IMPORTANT]
> **[Read the development roadmap first](ROADMAP.md)** · [Shared progress tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1)
> Verify each server feature with the official iSRO 1.696 client before integrating it in the Rust client.

A Rust server for local development against the official **iSRO 1.696** client. The companion [Rust client](https://github.com/peperonikiller/Silkroad-Rust-Client) uses the server's protocol and game-data crates.

**Development priority** — get each interaction working with the official client, verify the result on the server, then bring the Rust client up to the same behavior. Read [AGENTS.md](AGENTS.md) before contributing. The F10 Item Mall is reserved for the final phase.

## Start a local Windows server

1. Install stable Rust for Windows x64 MSVC, Visual Studio Build Tools with **Desktop development with C++** and a Windows SDK, Python 3.11 or newer, and Docker Desktop with Compose. Finish Docker Desktop's initial setup in Linux container mode. Make sure `cargo`, `docker` and either `py` or `python` work from a new terminal.
2. Extract the entire [server release](https://github.com/peperonikiller/Silkroad-RS-Emulator/releases/latest) into a short writable path such as `C:\Games\RustyRoad-Server`. You can also use a fresh clone. Keep the hidden `.cargo` and `.sqlx` folders.
3. Double-click **Start-RustyRoad.cmd**. On first use, choose your compatible iSRO 1.696 folder with Media, Data, Map and Particles PK2 files. Include Music.pk2 for Rust client downloads. If the archives are already in `Silkroad\`, the launcher uses them directly. No game files are included in the release.
4. Wait for **RustyRoad is ready**. Choose **Rusty (Local)** in the Rust launcher on the same PC and register or sign in. The game gateway listens at `127.0.0.1:15779`. Check the [agent status](http://127.0.0.1:15337/status).

The script builds from source, generates random local credentials once, starts PostgreSQL 16, applies pending migrations and starts the shard, game server, gateway, agent and launcher service. The first run needs Internet access for dependencies and the Docker image. All services use loopback. The launcher indexes the selected archives for local downloads unless you supply a separate `launcher-packs\` folder.

**Stop and restart.** Press Enter in the server window and wait for saves to finish. PostgreSQL stays available. To stop it too, run `docker compose stop db` from the same folder. Double-click the same script for future starts. It reuses the original settings, database and accounts.

**Keep your data.** A new installation gets a separate Docker volume. Back up the database, `.env` and generated `configs\` files before upgrading. Update the source in the same directory and keep the existing configuration and volume together. Never share generated settings or run `docker compose down -v` on a server whose data you want to keep.

**Troubleshooting.** See `target\local-server\` for build and service logs. If port 55432 is occupied before first setup, run `Start-RustyRoad.cmd --db-port 55433` from Command Prompt. To change the game folder after setup, stop the server and edit `[game].data-location` in `configs/agent_server.toml`. If setup detects partial settings, restore the missing files from your backup. The shortcut is for local development. Use the manual procedure below for custom deployments.

## Academy and Honor

[Local Academy testing](docs/academy.md) covers enrollment, graduation, Honor and the checks still needed with iSRO 1.696. Apply migration `20261228000003_academy_rewards.sql` before agent startup. Use paired builds on a disposable database for the optional rewards and panel.

## Current status

The [local server console](tools/smc/README.md#local-windows-server) shows service health, sessions, pending logins and world rates. Open [localhost:17888](http://localhost:17888/) directly on the server PC to save settings, restart an idle game agent, send notices or manage offline characters. Search for items by name, code or ID and preview their icons before giving them to a player. Run migrations through `20261227000001_local_console.sql` first. Set the local administrator password with `node tools/smc/configure-login.mjs` under the Windows account that runs the portal. Sign in with `Administrator` unless you configured another username. Update the agent and Rust client together for companion packets and iSRO 1.696 notices.

Remote Rust sign-in now uses the [HTTPS launcher service](docs/launcher-service.md#remote-sign-in). Deploy the service and allow `POST /v1/login` through the HTTPS proxy before distributing the new client. No new migration is required for login or cooldowns. Existing official clients keep their native login path.

HP, MP and Vigor each have a separate cooldown. The item consumed sets the timer for its whole group, even if the player switches stacks. See [scaled recovery, instant grains, cooldowns and test cases](docs/auto-potion.md#recovery-amounts).

The [roadmap](ROADMAP.md#current-progress) tracks open live checks for repairs, player exchange, riding and alchemy. The Rust alchemy window is still pending.

## Start here

| If you're working on | Start with |
| --- | --- |
| Login, roster and world entry | [Gateway](silkroad-gateway/src), [agent login](silkroad-agent/src/login), [login notes](docs/official-login-and-movement.md) |
| Packet layouts and pending requests | [Shared protocol](crates/silkroad-protocol), [request review](docs/official-request-review.md), [triage](docs/official-request-triage.md) |
| Equipment | [Slot checks and test scenarios](docs/equipment-moves.md) |
| Trading and companions | [Exchange settlement](docs/player-trading.md), [riding and dismount](docs/riding-horses.md), [pets and transports](docs/systems/companions.md) |
| Devil’s Spirit | [Awakening, extension gear, avatar equipment and testing](docs/devil-spirit.md) |
| Alchemy | [1.696 requests, rates, item storage and verification](docs/alchemy.md) |
| Inventory and travel | [Public drops and Reverse Return](docs/inventory-travel-1696.md), [teleport NPCs](docs/npc-1696.md#travel-from-an-ordinary-npc) |
| NPCs, shops and quests | [NPC interactions](docs/npc-1696.md), [merchant notes](docs/npc-merchants.md), [quest index](docs/quest-coverage.tsv) |
| Levelling | [Kills, quests and hours to the highest level](docs/leveling-estimate.md) |
| Combat, skills and parties | [Gameplay systems](silkroad-agent/src/game), [skill coverage](docs/skill-parity.md), [checking a skill across clients](#checking-a-skill-across-clients) |
| Character saves and schema | [Persistence](crates/silkroad-agent-persistence), [migrations](migrations) |

This is a work in progress. The last local quest audit found 903 available quests out of 1,248 records. A character sees a subset based on location, level, origin and prerequisites. See [quest coverage](docs/npc-quests.md) for outstanding routes and rules.

## Equipment wear and inventory

Weapons lose one durability point every **100 direct hits landed** on the primary target. Every **100 direct hits received**, one armor piece or shield loses one point in rotation. The agent counts the two separately. Partial counts reset on logout. The server sends the updated durability to both clients. The slower wear rate requires an updated agent and no new database migration.

See [equipment checks](docs/equipment-moves.md) for weapon swaps, broken gear, ammunition and passive bonuses. The [merchant notes](docs/npc-merchants.md) cover repair prices, portable hammers, buyback and personal storage. Use a matching Rust client for the updated storage, inventory and shop messages.

## Alchemy

The agent handles reinforcement, stones, tablet fusion, material processing, dismantling, sockets, awakening and rank changes. Apply [the equipment migration](migrations/20261225000001_equipment_alchemy.sql) before building against the database. Use a matching agent and shared protocol for alchemy items.

The [alchemy notes](docs/alchemy.md) distinguish the rates in 1.696 Media from local balance choices. The loopback test uses disposable gear. Confirm the official Y window on a separate test account before enabling destructive rolls on a shared server.

## Attendance rewards

Accounts can check in once per UTC day. The calendar resets on the first of each month. Days 1, 3, 5, 7, 14, 21 and 28 unlock speed boosts, Reverse Return Scrolls, a pick pet, a pet extension, an attack pet and a choice of avatar back attachment. Claim in any order before month-end for delivery to the account’s Item Chest.

The iSRO 1.696 calendar uses the event ID from character spawn to ask for the available choices. The shared packet still calls this field `page` for compatibility. See [attendance behavior and verification](docs/attendance.md) for the packet sequence and test procedure.

## Item Chest

An Item Chest claim needs enough free backpack slots for the entire reward. Each piece of equipment takes one slot. Stackable items split at the item's stack limit. For example, a reward of 33 swords stays available with 32 free slots. Free one more slot and claim again to receive all 33 together.

## Auto-Skills and Auto-Hunt

The agent already saves both settings sections and stops active hunting in town. The shared protocol now exposes ordered skill lists, gear assignments and hunting options to the Rust client. See the [automation contract and test plan](docs/automation.md) for packet details, remaining gaps and cross-client checks.

## Checking a skill across clients

The server decides when a cast succeeds, who receives a buff and when it ends. Each client chooses the animation, sound and particles from its installed game data. To investigate a missing effect, start with the official 1.696 client and repeat the same action in the Rust client.

| Action | What to check on the server |
| --- | --- |
| Cast a skill | A successful `0xB070` identifies the caster, skill, target and cast instance. For prepared actions, match the `0xB071` release to that instance in the [combat packets](crates/silkroad-protocol/src/combat.rs). |
| Apply or refresh a timed buff | Check the recipient, skill ID and token in `0xB0BD`. A refresh with the same token updates the timer. A remaining time of zero means the full duration. |
| Expire or cancel a buff | Match the `0xB072` removal to the buff token. Status changes such as stun use a separate `0x3057` mask. See the [world packets](crates/silkroad-protocol/src/world.rs). |

For a two-player check, cast Grass Walk, have an observer move out of sight and back, then wait for expiry. The observer should see the active loop on return without a second cast. Check [visibility](silkroad-agent/src/game/visibility.rs) and [world entry](silkroad-agent/src/game/join.rs) if the effect disappears on re-entry. Some item updates only reach the owner, and spawn snapshots omit pre-existing hostile status masks. The [Rust playback guide](https://github.com/peperonikiller/Silkroad-Rust-Client/blob/main/docs/skill-effects.md) lists the archive checks and outstanding live comparisons.

## Manual setup on Windows

To build, install Git, current stable Rust with the MSVC toolchain, Visual Studio C++ Build Tools and the Windows SDK. To run the local server, also install Python 3.11 or newer and Docker Desktop with Compose, and supply your own compatible 1.696 game data. Keep the services and database on loopback.

### 1. Clone and build

```powershell
git clone https://github.com/peperonikiller/Silkroad-RS-Emulator.git
git clone https://github.com/peperonikiller/Silkroad-Rust-Client.git
cd Silkroad-RS-Emulator
cargo build --locked
```

The second clone is optional for server-only work. Keep the directory names above when building the Rust client. Run Cargo from the server checkout so it picks up [the offline SQLx setting](.cargo/config.toml). Compilation uses the [checked-in query metadata](.sqlx) and needs no running PostgreSQL, database username, password or `.env`. If you only want binaries, stop here.

The optional packet viewer needs a native pcap SDK (`wpcap.lib` on Windows). Only use `cargo build --locked -p silkroad-packet-display` or `cargo build --locked --workspace` if you have that SDK.

### 2. Set up PostgreSQL before running the services

Run these commands from the server root. Start with a clean shell without a pre-existing `DATABASE_URL` override.

```powershell
python tools/setup_local.py
docker compose up -d --wait db
cargo run --locked -p silkroad-migrate
```

The setup script generates ignored local configuration from [templates](config-templates), with a random database password, cluster secret and administration token. It refuses to overwrite any existing file. If port 55432 is busy, choose another with `python tools/setup_local.py --db-port 55433` on the first run.

PostgreSQL 16 uses a named Docker volume. On later starts, reuse the configuration, start the database and rerun the migration command. It reads this checkout's generated `.env`. Keep the file with its volume. `docker compose stop db` stops the database and preserves progress.

### 3. Provide local data

Place compatible `Media.pk2`, `Data.pk2`, `Map.pk2` and `Particles.pk2` in the ignored `Silkroad/` directory, or configure `[game].data-location` in the generated `configs/agent_server.toml`. Keep the official game installation separate. No live database, game client or archives are distributed here.

For the Rust client, prepare the five client archives and database as described in [Launcher service](docs/launcher-service.md). The local registration helper remains available to server operators.

### 4. Start services in order

Use one terminal per row, with the server checkout as the working directory. Wait for each service to start.

| Order | Command | Local ports | Purpose |
| --- | --- | --- | --- |
| 1 | `cargo run --locked --bin silkroad-shard` | 15890, 15900 | Cluster coordination and administration |
| 2 | `cargo run --locked --bin silkroad-gameserver` | 16001 | Region simulation |
| 3 | `cargo run --locked --bin silkroad-gateway` | 15779 | Account login and server selection |
| 4 | `cargo run --locked --bin silkroad-agent` | 15780, 15337 | World sessions, gameplay and local status |
| 5 | `cargo run --locked -p silkroad-launcher --features service` | 15781 | Rust client updates and registration |

Check the agent with `Invoke-RestMethod http://127.0.0.1:15337/status`. Use an official test client already configured for `127.0.0.1:15779`. The Rust launcher registers accounts with the selected server's launcher service. Never reuse a production password. Stop services in reverse order after players log out.

## Testing and contributions

Run `python -m unittest discover -s tools -p test_start_local.py` for the local setup checks. These use temporary test settings and do not start services.

To test a clean build, run step 1 in a fresh checkout before generating any configuration. The build should also succeed with a stale `DATABASE_URL` in the shell. Unset any explicit `SQLX_OFFLINE=false` override for this check.

```powershell
cargo check --locked --workspace
cargo test --locked -p silkroad-agent -p silkroad-protocol -p silkroad-agent-persistence --lib --bins
```

When changing a SQLx query macro or its schema, migrate the development database in step 2 first. With SQLx CLI 0.8.6 installed, run the following from the repository root in a shell without an inherited `DATABASE_URL`. Review and commit the updated `.sqlx/query-*.json` files alongside the change. Keep `.env` local.

```powershell
cargo sqlx prepare --workspace -- --locked
cargo sqlx prepare --workspace --check -- --locked
```

Some additional tests depend on local archives or a disposable database. Review each ignored test before opting in. Include the request or action, expected result, actual result and reconnect behavior in a bug report. Keep player identifiers and credentials out of logs shared with others.

Use a branch and a pull request. For changes affecting the companion client, link its PR and include the tested server commit. See [agent and contributor rules](AGENTS.md) for the full verification order.

## Origins and license

Based on [A-Ekko/Silkroad-RS-Emulator](https://github.com/A-Ekko/Silkroad-RS-Emulator/tree/fd88c0b4ba323f3a2c4f289821970e465b14abcb) and the [Skrillax ecosystem](https://github.com/kumpelblase2/skrillax-network). This private source snapshot includes local changes to the protocol, gameplay, persistence, tests and development tooling. The original [license](LICENSE) is included.
