# Swarm

Open **Administration → Swarm** at `/admin#swarm`. Save settings, then start and confirm a run. Swarm defaults to disabled. Stop disconnects just the test clients. Disabling and saving also stops them. Restarting the console ends the run and never starts a new one automatically.

## First run

Use **Jangan · moving crowd**, three players, 30 seconds, one sign-in per second and a two-second action interval. Watch the session count, mean agent sign-in time and movement traffic. Switch to **Server health** for host metrics. Movement updates include nearby players. Attack requests do not prove damage, a kill or a win. The console audit file records end-of-run totals.

The runner uses real local agent sessions and the trusted loopback reservation service. It does not measure gateway passwords, launcher downloads or rendering. It cannot take a remote destination, credentials, character names or arbitrary packets from the admin page. It never retries a refused login. Allow room in the agent's **Session Limit** for humans and offline hunts. The runner caps each session at 64 characters, four sign-ins per second and three hours. A database lock prevents concurrent runs.

## Scheduled matches

* For random Battle Arena score or flag rules and So-Ok Capture the Flag, check **PvP scheduler** first. Start during registration. Include sign-in time, the remaining registration window, transfer and waiting time in the duration. Each participant registers once. Closed desks refuse the attempt. Combat uses basic attacks against visible test characters. Arena uses the assigned teams. So-Ok applies its own team checks. Flag tactics and objective completion still require players.
* For **Bandit Fortress**, choose an even number of fighters. Apply first during registration. Swarm creates two level-three guilds with at least seven members each. Only their masters sign in for the application step. Each starts with the 2,500,000 gold fee once. Further fees require funding those test characters. During the war select **join battle**. The fighters attempt the field gate and try basic attacks against visible members of the other test guild. Both guilds apply as attackers. The server enforces side rules. Structural objectives, defenders and winning a siege still require coordination.
* Results, standings, applications, fees, rewards, taxes and ownership can persist. Stopping cannot undo these. The runner does not set any scores or owners and does not bypass registration or capacity checks.

## Installation

Build from the repository root with `cargo build --locked -p silkroad-agent --example swarm`. Copy the resulting `target/debug/examples/swarm.exe` beside the local console's `server.mjs` (on other platforms use `swarm`). Install the matching SMC sources, include `/swarm.js` and `/api/swarm` in the existing admin proxy route and reload the console. Use the local agent root containing `configs/agent_server.toml` with loopback agent, RPC and PostgreSQL settings, server identifier 1 and the matching Media archive. The console keeps settings in its private settings directory.

The runner creates persistent non-login users named `rrswarmNNN` with matching `SwarmNNN` characters and a starter sword. It reserves 000–063 for crowd tests, 064–127 for Arena, 128–191 for So-Ok and 192–257 for SwarmEast and SwarmWest. Keep these accounts dedicated. An unexpected password marker, missing character or conflicting guild fails preparation. Existing selected test characters are placed back at the starting point and restored to starting health on reuse. No automatic deletion or currency refill occurs.

Run `node --test tools/smc/*.test.mjs` for console regression checks. Test paid applications, siege entry and matchmaking on a disposable realm before running a live battle.
