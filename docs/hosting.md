# Hosting RustyRoad on Windows

Start with [one working local world](../README.md#start-a-local-windows-server). This guide uses the **v0.1.3 source tree** for a persistent community host. Run PowerShell from the repository root as the Windows account that will own the services. Keep the same account for setup and restarts. The portal protects credentials for that Windows user.

## Choose the installation

| Goal | Install | Persistent state |
| --- | --- | --- |
| Try a world on one PC | Windows x64 ZIP, extracted in full | Entire portable folder including `world` |
| Run the website, customize or contribute | Source ZIP including dot folders, Rust MSVC, C++ Build Tools, Windows SDK, Python 3.11+, Docker Desktop with Linux containers, Node.js 22+ and npm | PostgreSQL volume, `.env`, `configs`, site content and the Windows SMC profile |
| Accept Internet players | Working private installation plus DNS, HTTPS, firewall rules and reachable game endpoints | Also preserve the proxy configuration and certificate state |

Keep the two database installations separate. A source checkout beside a portable world will create its own credentials and database. For an upgrade stay on the same installation path and restore from a tested backup if necessary.

## 1. Establish a baseline

```powershell
py -3 --version
rustc --version
docker compose version
docker info --format '{{.OSType}}'
node --version
.\Start-RustyRoad.cmd
```

Choose the folder with your own 1.696 archives. Keep the console open. On the first start the source launcher generates settings, brings up PostgreSQL 16, applies migrations and builds the services. If port 55432 is occupied, choose a free port with `--db-port 55433` on the first run. Keep the generated `.env` and `configs` together. Restore missing files from backup if a later launch reports incomplete configuration.

In a second PowerShell window at the same root, check the local endpoints.

```powershell
Invoke-RestMethod http://127.0.0.1:15337/status |
    Select-Object healthy, accepting, sessions, reservations
Test-NetConnection 127.0.0.1 -Port 15779 -InformationLevel Quiet
Test-NetConnection 127.0.0.1 -Port 15780 -InformationLevel Quiet
```

Expect both status flags and both TCP checks to be true. Sign in through the local launcher, create the character that will administer the website, enter the world, log out and sign in again. Check that the character persists. Keep a separate ordinary account for player-side checks.

| Service | Default | Exposure |
| --- | --- | --- |
| Gateway and agent | TCP 15779 and 15780 | Game clients must reach both. The gateway hands off to the agent’s advertised address. |
| Agent status | 127.0.0.1 port 15337 | Host only |
| Launcher service | 127.0.0.1 port 15781 | Use the [launcher HTTPS routes](launcher-service.md#remote-sign-in) for remote clients. |
| SMC and portal | localhost port 17888 | Local console, with selected website routes behind HTTPS |
| PostgreSQL, shard and game nodes | Generated settings under `.env` and `configs` | Keep private. No database, cluster or remote-control ports should be forwarded. |

For remote access, set the gateway destination in your client and the reachable IPv4 address and port in `external-address` in `configs/agent_server.toml`. Provide TCP forwarding to the actual listeners. A loopback listener needs a host-side forwarder. Router NAT alone cannot reach loopback. Keep the private service bindings intact. Test from outside your LAN through character selection and entry. A gateway login alone does not test the handoff. For the optional Rust launcher, check `/v1/manifest` locally first. The initial request indexes five archives. Publish only content you have permission to distribute.

## 2. Enable the server management console

```powershell
$env:SILKROAD_SMC_ROOT = (Get-Location).Path
node .\tools\smc\configure-login.mjs
& .\tools\smc\Local-SMC.ps1 -ServerRoot $env:SILKROAD_SMC_ROOT
```

Choose a unique 12–256 character password at the hidden prompts. The default operator name is `Administrator`. Open [the local dashboard](http://localhost:17888/), sign in and compare the overview with the status check. Use the same command with `-Stop` to stop just the dashboard. Keep local operator access available at `/operator` after enabling community sign-in.

* **Players** — search for a character and inspect saved inventory, account storage and the latest GM changes. Recent unsaved operations can lag. The local map shows positions by region. Keep it private.
* **Health & restarts** — check services and schedule restarts around players and stalls. Gold charts cover on-character balances. A change in the sample or storage transfers can affect the graph.
* **Seasonal events** — review the Chicago time schedule and reward weights. Freezing Winter accepts a fixed goal in multiples of ten. Zero uses the automatic goal. Lowering it past current progress can trigger rewards immediately.
* **PvP scheduler** — check the time zone and registration window before enabling a match. Use the [Swarm guide](../tools/smc/SWARM.md) only on a separate test world.

![Seasonal event settings showing the manual snowflake goal and the schedule, with sample data](previews/winter.png)

## 3. Link the community site

Back up the game database first. The site shares accounts with the shard. The initial setup links one existing character and grants website administration. Game GM privileges are separate. Use the actual shard ID, character name and a mailbox you control. If the account already has an email, it must match.

```powershell
$env:SILKROAD_SMC_ROOT = (Get-Location).Path
& .\tools\smc\Local-SMC.ps1 -ServerRoot $env:SILKROAD_SMC_ROOT -Stop
Push-Location .\tools\smc\community
npm ci --omit=dev --ignore-scripts
if ($LASTEXITCODE) { throw 'Package installation failed' }
$owner = @{
    character = Read-Host 'Existing operator character'
    email = Read-Host 'Operator email'
    server = [int](Read-Host 'Numeric server ID')
}
$owner | ConvertTo-Json -Compress | node setup.mjs
if ($LASTEXITCODE) { throw 'Check the account and database before continuing' }
node provision.mjs
if ($LASTEXITCODE) { throw 'Website role setup failed' }
Pop-Location
```

Provisioning creates the restricted `rusty_website` role and Windows-protected connection. The setup scripts use the owner's database connection from `.env`. Keep these scripts, dependencies and secrets outside the public web root. The application runs through Node. Never serve the checkout as static files.

Create `%LOCALAPPDATA%\SilkyRoad\SMC\community.json` with the public hostname and the same numeric shard ID. Replace both examples. Preserve an existing file when upgrading.

```json
{"publicHost":"game.example.org","server":1}
```

Start the local console again. Configure DNS and TLS for that exact hostname. A minimal Caddy example follows. Keep diagnostics and operator sign-in private. For remote administration restrict access to trusted admins and use the expanded routes below. Review the [full portal route list](../tools/smc/community/README.md) before adding any administrative routes.

```caddyfile
game.example.org {
    @site path / /b /genie /community/*
    handle @site {
        reverse_proxy 127.0.0.1:17888 {
            header_up -Forwarded
            header_up X-Rusty-Portal caddy
        }
    }
    handle {
        respond 404
    }
}
```

Keep forwarding headers under the proxy’s control. Use the [bundled Caddy rules](../tools/smc/community/portal-routes.caddy) for the expanded site, including request limits for artwork. Check HTTPS sign-in using the linked email and game password. Confirm that an ordinary player cannot open admin tools. For admin access from a trusted network, add the dashboard paths in the [console guide](../tools/smc/README.md) behind an access restriction. Include the script and API paths for the sections you expose. The minimal example deliberately leaves `/admin` local. When upgrading the full dashboard, update the proxy routes and reload Caddy. The Players page uses `/api/radar`, `/api/map-tile` and `/api/holdings`. Anonymous requests with the correct Origin should return 403. An empty 404 means the request missed the dashboard.

## 4. Send verification and recovery mail

RustyRoad sends transactional email through **Brevo’s HTTPS API**. There is no local SMTP daemon to install.

1. Verify your sending identity with Brevo. Generate an API key dedicated to this site and keep outbound HTTPS available to `api.brevo.com`.
2. Open [Sender on the host](http://localhost:17888/#sender). Enter the verified sender details and API key, request the test message and confirm its code. An SMTP password will fail here.
3. In the player dashboard open **Account settings**, verify your own address and exercise password recovery with a test account. Unverified addresses cannot recover a password.
4. If delivery fails, check the sender identity, key, provider delivery log and spam folder. Never paste keys or confirmation codes into an issue. Disabling mail removes the saved key. Reconfigure it after a host-account change.

## 5. Connect a Discord server

1. Review your published `/community/discord-terms` and `/community/discord-privacy` pages. Create a dedicated application in the [Discord Developer Portal](https://discord.com/developers/applications). Open **Server → Discord Integration → Setup guide** in the dashboard.
2. Copy the exact redirect URL into OAuth2. Leave the Interactions Endpoint URL blank. Enable Guild Install with `bot` and `applications.commands`. In Discord enable Developer Mode to copy IDs.
3. Enter the application and server IDs in **Connection** and follow the generated install link. Create or select three channels for stats, server status and public Global chat. Grant the bot View Channel and Send Messages there. Allow application commands in stats. Leave Administrator and Message Content off.
4. Enter the channel IDs, bot token and OAuth2 client secret. Run **Check access** with your current website admin password. Save, allow about 15 seconds for reload, then confirm the status post. Test sending in a private test server first. Access checks alone cannot confirm delivery.
5. Link a test player through the account dashboard. Try `/help`, `/status`, `/stats` and `/silk`. Check `/parties` and `/guilds`. A linked eligible guild master can use `/recruit` and `/recruit-stop`. Sale messages require player opt-in with `/sales` and open DMs. Use `/sales-stop` to unsubscribe. Enable world announcements separately for Unique alerts, party openings, event reminders, results and weekly summaries.
6. For membership sync, enable Server Members Intent. Give Manage Roles only for role management. Put the bot above the roles it manages and below privileged roles. Enter role IDs, check a linked and unlinked account and review the [membership rules](../tools/smc/community/README.md#optional-membership-roles).
7. For subscriptions, the server owner completes Discord billing and tier setup. Enable subscriber sync and select the actual monthly tier under **Supporter rewards**. In **Supporters** check the subscriber list and account links before choosing a whole Premium Silk amount. Zero pauses credits. Each eligible link can receive one credit per UTC calendar month. There is no backfill. Unlinking the account does not cancel billing.

Pause the integration during credential rotation or troubleshooting. Resume and recheck the status channel, account linking and optional role sync. The setup guide and [command table](../tools/smc/community/README.md#discord-slash-commands) describe the individual permissions.

## 6. Test the player economy

| Dashboard | Suggested test on a disposable account |
| --- | --- |
| Monster drops | Search by code or ID and inspect the source. Set the killer level, region, summon state and respawn delay. Simulate 10,000 kills before changing anything. The simulator awards nothing. Saving a rule changes real loot. |
| Quest drops | The optional `community-quest-rates = true` setting under `[game.loot]` requires an agent restart. Review the [matched quest pairs](systems/progression-lab.md#collection-quests) first. The hidden official rates remain uncertain. |
| Silk & AFK | Choose Normal or Premium hourly Silk and the inactivity timeout. Compare active and idle earning intervals. An idle account should stay connected and keep its stall. |
| Item Mall and Genie | Confirm the correct account and balances. Exchange one Premium Silk for one Normal Silk. The conversion is one way. Check the Lamp room cost and odds before a test roll and reconcile the reward. Keep the owner’s F10 walkthrough separate. |
| Botting | Select a character and configure a training area and skills. Check [online and offline hunting requirements](web-hunting.md) before starting. |

## 7. Upgrade and recover

* **Portable** — stop the old window cleanly, wait for PostgreSQL to stop and copy the entire folder. Extract the new release separately. Follow START-HERE.txt. Keep the database, .env and generated configuration together. Reconcile custom loot rules before restarting.
* **Source** — take a PostgreSQL backup and restore it to a disposable database first. Save the matching source revision, .env, configs, local portal data, custom assets and SMC profile. Stop writes and take a final backup. Run the matching game migrations before upgrading the portal. Never remove the Docker volume during an upgrade.
* **Existing portal** — from `tools/smc/community`, install locked dependencies again. Check [upgrade instructions](../tools/smc/community/README.md) for skipped versions. After the Silk conversion migration apply `silk.sql`. After the job and consignment migrations apply `upgrade-grants.sql`, `discord.sql`, then `companion.sql` as database owner. Check the target database first. With a separate agent role follow the additional grants in the Discord section.
* **Validate** — check agent status, gateway handoff, an existing character, portal login, a read-only inventory view, email and bot status. Review dashboards for stale data. For rollback, restore the matching database and files together before allowing new writes. Re-provision protected credentials under a new Windows identity.

For logs and service controls see [SMC](../tools/smc/README.md). Keep logs, backups, account information and private archives out of Git and release attachments.
