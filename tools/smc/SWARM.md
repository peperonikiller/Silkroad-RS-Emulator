# Swarm

Open **Administration → Swarm** at `/admin#swarm`. Save settings, then start and confirm a run. Swarm defaults to disabled. Stop disconnects just the test clients. Disabling and saving also stops them. Restarting the console ends the run and never starts a new one automatically.

## Local Mangyang hunt

The supervised runner also accepts `mangyang 12 300 2 1000` for a five-minute field test, using the same local-only checks, stdin control and dedicated Population fixtures. The bots walk across the south bridge at Jangan, spread out and target Mangyangs. Keep the command pipe open. The 25-slot reserve applies even to a requested roster of 975.

The report counts bots currently seeing a target in `field`, bots with confirmed attacks in `hunters`, distinct attacked targets observed dying in `kills` and per-bot reward observations in `credits`. Several bots can observe the same death. These are test observations, not authoritative kill awards. This scenario is only in the runner.

## First run

Use **Jangan · moving crowd**, three players, 30 seconds, one sign-in per second and a two-second action interval. Watch the session count, mean agent sign-in time and movement traffic. Switch to **Server health** for host metrics. Movement updates include nearby players. Attack requests do not prove damage, a kill or a win. The console audit file records end-of-run totals.

The runner uses real local agent sessions and the trusted loopback reservation service. It does not measure gateway passwords, launcher downloads or rendering. It cannot take a remote destination, credentials, character names or arbitrary packets from the admin page. It never retries a refused login. The **Total server slots** setting defaults to 1,000 and accepts 1 through 10,000. Restart the game agent to apply changes. Population runs reserve 25 slots at the active limit and still allow at most 975 bots per run. Every bot takes a normal session slot. Use up to eight sign-ins per second and a duration of up to three hours. A database lock prevents concurrent runs.

## Population and headroom

Choose **Population** for a paced ramp across six towns. For example, 975 players at eight sign-ins per second for 205 seconds leaves roughly a minute at peak. The duration includes sign-ins. The runner samples sessions and reservations every second, allowing for in-flight bot logins. It pauses admissions at 975 combined slots and releases bots when the total rises above 975. This targets 25 free slots on a 1,000-session agent. Concurrent human admissions can temporarily reduce that margin. The runner assumes this limit even on other installations.

Population characters receive game traffic and maintain their connections. Use patrol orders for movement. Crowd and battle scenarios support up to 64 characters. Monitor peak online, mean and 95th percentile sign-in times, incoming game packets per second across the roster, and failed sessions. When the timer expires, population bots log out in batches of 20 every half second. Stop is immediate. The controller also checks available memory (2 GiB minimum) and runner updates. Lost database or agent health and five session failures end the run.

## Local MCP

Run `node <console-directory>/swarm-mcp.mjs` as a stdio MCP server under the same Windows account as the local console. Restrict access to the console settings folder to the account running the console. The adapter uses a local named pipe and a random secret. Save **Enable Swarm** and the local MCP option in the admin panel to permit commands.

* `swarm_status` returns the saved settings, revision and latest run. It works with control disabled.
* `swarm_start` takes the current `revision` and the exact saved scenario as `confirm`. Only admins can change the saved workload through the panel.
* `swarm_order` takes `{"order":"pause"}` or `{"order":"resume"}` to control new sign-ins. The run timer continues. Use one-based inclusive roster positions for connected bots, for example `{"order":"patrol","first":1,"last":6}`. Patrol supports up to 64 bots at once in Population or Crowd. Use `hold` to stop new actions, `normal` to restore defaults or `leave` to disconnect. In combat, `focus` also needs a visible opponent's roster position as `target`.
* `swarm_stop` ends the active Swarm. It never disconnects ordinary players.

## Scheduled matches

* For random Battle Arena score or flag rules and So-Ok Capture the Flag, check **PvP scheduler** first. Start during registration. Include sign-in time, the remaining registration window, transfer and waiting time in the duration. Each participant registers once. Closed desks refuse the attempt. Arena uses basic attacks against visible test characters on opposing teams. In So-Ok the bots follow the bends into their own guard room, attack key guards, select the dropped key, cross the team door and channel the flag back to their own pole. The route stops at the first plant. It does not contest an enemy capture or chase players.
* For **Bandit Fortress**, choose an even number of fighters. Apply first during registration. Swarm creates two level-three guilds with at least seven members each. Only their masters sign in for the application step. Each starts with the 2,500,000 gold fee once. Further fees require funding those test characters. During the war select **join battle**. The fighters attempt the field gate and try basic attacks against visible members of the other test guild. Both guilds apply as attackers. The server enforces side rules. Structural objectives, defenders and winning a siege still require coordination.
* Results, standings, applications, fees, rewards, taxes and ownership can persist. Stopping cannot undo these. The runner does not set any scores or owners and does not bypass registration or capacity checks.

## Installation

Build from the repository root with `cargo build --locked -p silkroad-agent --example swarm`. Copy the resulting `target/debug/examples/swarm.exe` beside the local console's `server.mjs` (on other platforms use `swarm`). Install the matching SMC sources, include `/swarm.js` and `/api/swarm` in the existing admin proxy route and reload the console. Use the local agent root containing `configs/agent_server.toml` with loopback agent, RPC and PostgreSQL settings, server identifier 1 and the matching Media archive. The console keeps settings in its private settings directory.

The runner creates persistent non-login users named `rrswarmNNN` with matching `SwarmNNN` characters. New So-Ok characters receive a level 80 strength build with armor, jewelry and a ninth-degree glaive. Other new characters get a starter sword. It reserves 000–063 for crowd tests, 064–127 for Arena, 464–527 for So-Ok (the older 128–191 roster is left alone), 192–257 for SwarmEast and SwarmWest and 1000–1974 for Population. Keep these accounts dedicated. An unexpected password marker, missing character or conflicting guild fails preparation. Existing selected test characters are placed back at the starting point and restored to starting health on reuse. No automatic deletion or currency refill occurs.

Run `node --test tools/smc/*.test.mjs` for console regression checks. Test paid applications, siege entry and matchmaking on a disposable realm before running a live battle.
