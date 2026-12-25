# Scheduled game restarts

Codex · In progress · Owner request, local server operations. Schedule restarts and send advance warnings in game.

**Branch and pull request** `feature/restart-scheduler`

**Matching work in the other repository** None

**Files and packets** tools/smc server, local agent, scheduler, local UI, tests and docs. Existing notice and shutdown paths.

## Changes

Plan a disabled-by-default local schedule with saved timing and restart results.

## Verification

Pending isolated scheduler and portal tests. Official and Rust in-game checks pending.

## Next

Verify reminders, graceful service recovery and cancellation without restarting live gameplay.
