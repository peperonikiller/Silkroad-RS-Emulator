# Scheduled restart with a public game address

Codex · In progress · Owner request for the scheduler and remote official client connection. Preserve local ownership checks when the game advertises a public endpoint.

**Branch and pull request** `fix/scheduler-advertised-address` from `8b188238`

**Matching work in the other repository** None

**Files and packets** tools/smc world-restart.mjs, scheduler tests and README. No protocol changes.

## Changes

Accept the configured agent advertisement on a verified local listener when checking cluster membership.

## Verification

Pending isolated and read-only deployment checks. Official and Rust game restart verification pending.

## Next

Check the public registration path without sending shutdown to the live server.
