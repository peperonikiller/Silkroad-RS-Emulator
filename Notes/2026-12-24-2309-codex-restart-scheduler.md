# Scheduled game restarts

Codex · Handoff · Owner request, local server operations. Portal controls and isolated restart checks passed.

**Branch and pull request** `feature/restart-scheduler` from `34246dd4`. Local only.

**Matching work in the other repository** None

**Files and packets** `tools/smc` local server, UI, schedule state, Windows recovery worker, tests and README. Existing shard notice and graceful shutdown endpoints. No wire or schema changes.

## Changes

A local administrator can choose a server time and weekdays. The portal service persists each run and its notice milestones. The worker verifies the local pair, requests one graceful shutdown and checks the replacement world and agent. Manual restart remains idle-only. Scheduled restarts are disabled initially.

## Verification

All 17 Node console tests passed. Edge on a disposable console saved, reloaded and disabled a schedule. A Windows fixture with separate loopback ports, fake services and a simulated clock received the warning before shutdown, replaced the agent and world and kept the shard PID. The local play server passed a read-only ownership and cluster check. The new local dashboard was opened in Edge and verified disabled with the game processes unchanged.

Official iSRO 1.696 and Rust in-game warnings and reconnects are pending. No live warning or game restart was triggered during these checks.

## Next

For an attended run, choose a time over 15 minutes ahead on the test host. Check both clients for warnings, review shutdown saves, reconnect and verify the last run. No migration or client rebuild required. Reload only the local console after deploying these files.
