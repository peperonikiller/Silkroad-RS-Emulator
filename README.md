# Silkroad RS Emulator

RustyRoad is a Silkroad Online server written in Rust. We test gameplay with the **official iSRO 1.696 client** first. The companion [Rust client](https://github.com/peperonikiller/Silkroad-Rust-Client) shares the server’s protocol and game data.

[Run it on Windows](#start-a-local-windows-server) · [Development roadmap](ROADMAP.md) · [Progress tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1) · [Contributor board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54)

## Current status

**December 28, 2026** · The server supports character creation, world entry, combat, questing and multiplayer play. The features below are in the code. Some require configuration or a scheduled event, and several still need in-game testing.

| Area | What you can do |
| --- | --- |
| Characters and gear | Learn [skills](docs/skill-parity.md), earn [titles](docs/systems/titles.md), repair or buy back [equipment](docs/npc-merchants.md) and upgrade it with [alchemy](docs/alchemy.md). |
| Quests and dungeons | Explore Jangan Cave, finish the [White Viper story](docs/systems/white-viper.md) and enter [Forgotten World](docs/systems/forgotten-world.md) or the [Dungeon of Vicious Shadows](docs/systems/vicious-shadows.md). |
| Trading and jobs | [Trade with another player](docs/player-trading.md), open a [stall](docs/systems/stalls.md) or choose Hunter or Thief for [personal trades and NPC caravans](docs/systems/legend-vii-sources.md). |
| Group play | Form [parties](docs/systems/party-basics.md), hunt [Uniques](docs/systems/unique-drop-audit.md) and fight for the Bandit Fortress with [siege vehicles](silkroad-agent/src/game/fortress/siege.rs). |
| PvP | Compete in [Battle Arena](docs/systems/battle-arena.md), [Capture the Flag](docs/systems/capture-the-flag.md) and [Styria Clash](docs/systems/styria.md). Styria registration starts disabled. |
| Events and rewards | Claim [attendance rewards](docs/attendance.md), complete [daily Genie quests](docs/systems/genie.md) and join [Freezing Winter, Lucky Boxes, Event Letters or Balloon Carnival](docs/systems/seasonal-events.md) when scheduled. |
| Hunting | Use [Auto-Skills and Auto-Hunt](docs/automation.md) in game or manage online and offline hunts from the [web portal](docs/web-hunting.md). |

**Quest coverage** · The [level 110 audit](docs/npc-quests.md) lists **991 of 1,248 records as available**. Of the remaining 257, 252 are above level 110. The other five are a guide entry, two tutorial notices and two trade quests that require level 111+ monsters. A server with a higher level limit offers 237 of these, see [Jupiter](docs/systems/jupiter.md), [Arabia](docs/systems/arabia.md) and the [Sky Temple](docs/systems/sky-temple.md). Check the [quest index](docs/quest-coverage.tsv) for individual requirements. Each character sees only the quests they qualify for.

### What needs testing next

1. **Verified Level 110** starts with login, movement, combat and reconnect. Pick a check from the [server inventory](docs/parity-audit.md) using the [six phases](ROADMAP.md#development-order).
2. **Two-player interactions** need checks from both sides. Trade an item, ride across a region boundary and verify what each player sees after reconnecting.
3. **Recent additions** need official-client playtests, especially [Fortress War](docs/systems/fortress-war.md), the White Viper finale and the [20-second restrictions after combat](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/200).

The F10 Item Mall is deferred until the owner’s walkthrough.

## Start a local Windows server

**Before you start**, install stable Rust for Windows x64 (MSVC), Visual Studio Build Tools with **Desktop development with C++** and a Windows SDK, Python 3.11 or newer, and Docker Desktop with Compose. Start Docker in Linux container mode. The first build needs internet access.

1. Extract the [latest server release](https://github.com/peperonikiller/Silkroad-RS-Emulator/releases/latest) or clone this repository into a writable folder such as `C:\Games\RustyRoad-Server`. Keep the hidden `.cargo` and `.sqlx` folders.
2. Double-click **Start-RustyRoad.cmd**. Choose your own iSRO 1.696 folder containing `Media.pk2`, `Data.pk2`, `Map.pk2` and `Particles.pk2`. Rust client downloads also require `Music.pk2`. The release contains no game files.
3. Wait for **RustyRoad is ready**. The script builds the server, sets up PostgreSQL 16, applies migrations and starts the local services. Leave the window open and check [agent status](http://127.0.0.1:15337/status).
4. On the same PC, select **Rusty (Local)** in the Rust launcher to register or sign in. For an official test client, use one configured for the local gateway at `127.0.0.1:15779`.

**Stop and restart** · Press Enter in the server window and wait for saves to finish. PostgreSQL stays running. To stop it too, run `docker compose stop db` in the server folder. Use the same script and folder next time to keep your accounts.

> [!WARNING]
> Before upgrading, back up the database, `.env` and `configs/` together. A fresh setup creates a separate database volume. Running `docker compose down -v` removes the volume and its saved characters.

### Troubleshooting and administration

| If you need to… | Where to start |
| --- | --- |
| Diagnose startup | Check `target\local-server\` for logs. If port 55432 is busy on first setup, run `.\Start-RustyRoad.cmd --db-port 55433`. Restore missing settings from backup if setup reports a partial installation. |
| Change game data | Stop the server and update `data-location` under `[game]` in `configs/agent_server.toml`. The launcher uses those archives unless you provide a separate `launcher-packs/` folder. |
| Monitor the server | Set up the optional [local admin console](tools/smc/README.md#local-windows-server) to check sessions, view service health, adjust rates and send notices. |
| Connect remotely | The Windows shortcut runs on localhost. See the [HTTPS launcher guide](docs/launcher-service.md#remote-sign-in) for remote Rust sign-in. The official client uses the game gateway. |

<details>
<summary>Manual setup on Windows</summary>

Use this route to build from source and start each service yourself. Install Git in addition to the tools above. Keep all services on localhost.

```powershell
git clone https://github.com/peperonikiller/Silkroad-RS-Emulator.git
cd Silkroad-RS-Emulator
cargo build --locked
```

Build from the repository root so Cargo finds the [offline SQLx settings](.cargo/config.toml) and [query metadata](.sqlx). Building the optional packet viewer or the full workspace also requires a native pcap SDK (`wpcap.lib` on Windows). If you build the Rust client, clone it beside the server repository.

For a **new installation**, open a shell with no `DATABASE_URL` override. Run the following in the server root. On later starts, skip the first command and keep the generated settings.

```powershell
python tools/setup_local.py
docker compose up -d --wait db
cargo run --locked -p silkroad-migrate
```

Put the four server archives in `Silkroad/` or configure `data-location` as described above. For Rust client downloads, follow the [launcher setup](docs/launcher-service.md#local-setup). Start each service in a separate terminal from the repository root, waiting for each one to start before continuing.

| Order | Command | Local ports | Purpose |
| --- | --- | --- | --- |
| 1 | `cargo run --locked --bin silkroad-shard` | 15890, 15900 | Cluster coordination and administration |
| 2 | `cargo run --locked --bin silkroad-gameserver` | 16001 | Region simulation |
| 3 | `cargo run --locked --bin silkroad-gateway` | 15779 | Account login and server selection |
| 4 | `cargo run --locked --bin silkroad-agent` | 15780, 15337 | World sessions, gameplay and local status |
| 5 | `cargo run --locked -p silkroad-launcher --features service --bin silkroad-launcher-service` | 15781 | Rust client updates and registration |

Run `Invoke-RestMethod http://127.0.0.1:15337/status` to check the agent. After players log out, stop services in reverse order.

</details>

## Testing and contributions

Read the [roadmap](ROADMAP.md) and [contributor rules](AGENTS.md). Check the [board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54) and [task notes](Notes/README.md) before editing. Work on a branch and link related pull requests.

Run these checks from the server root. The first command tests Windows setup with temporary settings. Some gameplay tests require private archives or a disposable database.

```powershell
python -m unittest discover -s tools -p test_start_local.py
cargo check --locked --workspace
cargo test --locked -p silkroad-agent -p silkroad-protocol -p silkroad-agent-persistence --lib --bins
```

For gameplay changes, record the action, expected result, actual result and saved state after reconnecting. Compare the official 1.696 client on this server with live international Silkroad. Rust client work is paused. Keep credentials, player data, logs and game files out of Git.

<details>
<summary>Where to find the code</summary>

| To trace… | Start here |
| --- | --- |
| Sign-in and world entry | [Gateway](silkroad-gateway/src), [agent login](silkroad-agent/src/login) and [movement notes](docs/official-login-and-movement.md) |
| Requests and replies | [Shared protocol](crates/silkroad-protocol) and [message review](docs/official-message-review.md) |
| Gameplay | [Game systems](silkroad-agent/src/game), [equipment checks](docs/equipment-moves.md), [pets](docs/systems/companions.md) and [riding](docs/riding-horses.md) |
| Character saves | [Persistence](crates/silkroad-agent-persistence) and [database migrations](migrations) |

</details>

<details>
<summary>Checking a skill across clients</summary>

The server decides when a cast succeeds, who receives a buff and when it ends. Each client chooses the animation, sound and particles from its installed game data. To investigate a missing effect, start with the official 1.696 client and repeat the same action in the Rust client.

| Action | What to check on the server |
| --- | --- |
| Cast a skill | A successful `0xB070` identifies the caster, skill, target and cast instance. For prepared actions, match the `0xB071` release to that instance in the [combat packets](crates/silkroad-protocol/src/combat.rs). |
| Apply or refresh a timed buff | Check the recipient, skill ID and token in `0xB0BD`. A refresh with the same token updates the timer. A remaining time of zero means the full duration. |
| Expire or cancel a buff | Match the `0xB072` removal to the buff token. Status changes such as stun use a separate `0x3057` mask. See the [world packets](crates/silkroad-protocol/src/world.rs). |

For a two-player check, cast Grass Walk, have an observer move out of sight and back, then wait for expiry. The observer should see the active loop on return without a second cast. Check [visibility](silkroad-agent/src/game/visibility.rs) and [world entry](silkroad-agent/src/game/join.rs) if the effect disappears on re-entry. Some item updates only reach the owner, and spawn snapshots omit pre-existing hostile status masks. The [Rust playback guide](https://github.com/peperonikiller/Silkroad-Rust-Client/blob/main/docs/skill-effects.md) lists the archive checks and outstanding live comparisons.

</details>

<details>
<summary>Refreshing SQLx after a query or schema change</summary>

Migrate a disposable development database first. With SQLx CLI 0.8.6 installed, run these commands from the server root without an inherited `DATABASE_URL`. Review and commit the updated `.sqlx/query-*.json` files with the change.

```powershell
cargo sqlx prepare --workspace -- --locked
cargo sqlx prepare --workspace --check -- --locked
```

</details>

## Origins and license

Based on [A-Ekko/Silkroad-RS-Emulator](https://github.com/A-Ekko/Silkroad-RS-Emulator/tree/fd88c0b4ba323f3a2c4f289821970e465b14abcb) and the [Skrillax ecosystem](https://github.com/kumpelblase2/skrillax-network). This private source snapshot includes local changes to the protocol, gameplay, persistence, tests and development tooling. The original [license](LICENSE) is included.
