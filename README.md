# RustyRoad · Silkroad RS Emulator

A Rust game server for the **international Silkroad Online 1.696 client**, with a local Windows launcher, optional community website and a separate [Rust client](https://github.com/peperonikiller/Silkroad-Rust-Client). Start with a private world on one PC. Add the portal, mail and Discord independently.

**[Download v0.1.5 for Windows x64](https://github.com/peperonikiller/Silkroad-RS-Emulator/releases/download/v0.1.5/RustyRoad-Server-v0.1.5-Windows-x64.zip)** · [Source and checksums](https://github.com/peperonikiller/Silkroad-RS-Emulator/releases/tag/v0.1.5) · [Host a community server](docs/hosting.md) · [Roadmap](ROADMAP.md) · [Progress tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1) · [Contributor board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54)

## Start playing locally

1. Download **RustyRoad-Server-v0.1.5-Windows-x64.zip** and its matching `.sha256`. Run `Get-FileHash .\RustyRoad-Server-v0.1.5-Windows-x64.zip -Algorithm SHA256` in PowerShell and compare the whole hash. Extract the entire archive into a short, writable directory.
2. Run **Start-RustyRoad.cmd**. Choose your own 1.696 directory containing `Media.pk2`, `Data.pk2`, `Map.pk2` and `Particles.pk2`. Add `Music.pk2` for launcher downloads. The portable distribution includes its own Python and PostgreSQL. Game archives and player accounts are excluded.
3. Wait for **RustyRoad is ready**. Check [local status](http://127.0.0.1:15337/status) for `healthy` and `accepting`. Use the compatible local launcher to register. Connect the local test client to `127.0.0.1:15779`.
4. Press **Enter** in the console to save and stop. Keep the folder together. On an upgrade, read **START-HERE.txt** first and back up the entire stopped installation, including `world`, `.env` and `configs`.

For the website and full operations stack, follow the [source installation](#start-a-local-windows-server) and [hosting guide](docs/hosting.md). The portable shortcut runs the game services. Install SMC separately from the matching source.

## Current status

**January 1, 2027 · v0.1.5** · The catalog covers both origins and includes level 140 content. Our next milestone is a verified journey from creation to the cap. [Local test evidence and gaps](docs/systems/progression-lab.md) distinguish working code, simulations and comparisons with iSRO.

| Recent work | Evidence and remaining work |
| --- | --- |
| Loot | Scanned 8,393 enabled monster records per archive. 1,877 have general plans. Job, event and scripted actors need separate review. Search, edit and simulate up to 50,000 kills in the portal. Official boss probabilities remain open. |
| Progression | Tested gate transfers around Jupiter, Baghdad, Arabia and Sky Temple. Kerim required a party with the leader entering first. Recheck treasure, resets and both origins at level 140. |
| Jobs and competition | Protected-town disconnects retain qualifying loaded cargo. Road disconnects unload once. Job totals, recent match results and scheduling are available. Live siege and reward checks remain. |
| Operations | Inspect saved inventory, storage and GM history. Review local world positions, performance and gold trends. An alert is a reason to investigate, never an automatic penalty. |
| Community | Player accounts, hunt controls, Item Mall, Genie’s Magic Lamp, one-way Premium Silk conversion, monthly supporter grants, AFK rules, Discord commands and optional alerts. |

![Admin dashboard showing service health, players and events with sample data](docs/previews/overview.png)

### Publish a replacement download

In **Admin → Downloads**, expand the product, enter a fresh numeric version such as `1.0.2`, choose your reviewed ZIP and select **Upload ZIP and save**. For RustyRoadBot, upload the matching **RustyRoadBot-Source** ZIP first, then the **RustyRoadBot** ZIP with the same version. The source follows the selected bot release.

The portal checks the archive before switching the download link. It keeps the current visibility, title and description. To roll back, choose an earlier ZIP under **Release** and save. Existing files cannot be overwritten.

Use Node.js 24 with the portal dependencies installed. Allow requests of at least 224 KiB through your proxy. Each archive can contain up to 15,000 entries, 128 MiB compressed and 512 MiB unpacked. Check the contents and provenance yourself before publishing. Archive validation does not scan for malware.

### Changes in v0.1.5

- Reverse Return keeps the scroll and explains the level requirement when a map destination is above the character’s level.
- Successful alchemy stone rolls identify the changed option and value. Skill Restore scrolls reset skills and masteries for eligible characters.
- Community administrators can upload versioned ZIPs and roll back a download from the portal. Install the matching website dependencies before restarting the portal.

The portable server uses the same 102 migrations as v0.1.4. Back up your stopped server before upgrading. Keep your existing world and settings.

### Gameplay features

| Area | What you can do |
| --- | --- |
| Characters and gear | Learn [skills](docs/skill-parity.md), earn [titles](docs/systems/titles.md), repair or buy back [equipment](docs/npc-merchants.md) and upgrade it with [alchemy](docs/alchemy.md). |
| Quests and dungeons | Explore Jangan Cave, finish the [White Viper story](docs/systems/white-viper.md) and enter [Forgotten World](docs/systems/forgotten-world.md) or the [Dungeon of Vicious Shadows](docs/systems/vicious-shadows.md). |
| Trading and jobs | [Trade with another player](docs/player-trading.md), open a [stall](docs/systems/stalls.md) or choose Hunter or Thief for [personal trades and NPC caravans](docs/systems/legend-vii-sources.md). |
| Group play | Form [parties](docs/systems/party-basics.md), hunt [Uniques](docs/systems/unique-drop-audit.md) and fight for the Bandit Fortress with [siege vehicles](silkroad-agent/src/game/fortress/siege.rs). |
| PvP | Compete in [Battle Arena](docs/systems/battle-arena.md), [Capture the Flag](docs/systems/capture-the-flag.md) and [Styria Clash](docs/systems/styria.md). Styria registration starts disabled. |
| Events and rewards | Claim [attendance rewards](docs/attendance.md), complete [daily Genie quests](docs/systems/genie.md) and join [Freezing Winter, Lucky Boxes, Event Letters or Balloon Carnival](docs/systems/seasonal-events.md) when scheduled. |
| Hunting | Use [Auto-Skills and Auto-Hunt](docs/automation.md) in game or manage online and offline hunts from the [web portal](docs/web-hunting.md). |

**Quest coverage** · With the default level cap of 140, [1,245 of 1,248 records](docs/npc-quests.md) have available routes across the two origins. The remaining three are a guide entry and two notices. Check the [quest index](docs/quest-coverage.tsv) for individual requirements, including [Jupiter](docs/systems/jupiter.md), [Arabia](docs/systems/arabia.md) and [Sky Temple](docs/systems/sky-temple.md).

### What needs testing next

1. **Verified Level 140** starts with login, movement, combat and reconnect. Pick a check from the [server inventory](docs/parity-audit.md) using the [six phases](ROADMAP.md#development-order).
2. **Two-player interactions** need checks from both sides. Trade an item, ride across a region boundary and verify what each player sees after reconnecting.
3. **Recent additions** need official-client playtests, especially [Fortress War](docs/systems/fortress-war.md), the White Viper finale and the [20-second restrictions after combat](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/200).

The F10 Item Mall is deferred until the owner’s walkthrough.

## Start a local Windows server

**Building the source package** · First install stable Rust for Windows x64 (MSVC), Visual Studio Build Tools with **Desktop development with C++** and a Windows SDK, Python 3.11 or newer, and Docker Desktop with Compose. Start Docker in Linux container mode. The first build needs internet access.

1. Extract the **source** ZIP from the [release page](https://github.com/peperonikiller/Silkroad-RS-Emulator/releases/latest) or clone this repository into a writable folder such as `C:\Games\RustyRoad-Server`. Keep the hidden `.cargo` and `.sqlx` folders.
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
