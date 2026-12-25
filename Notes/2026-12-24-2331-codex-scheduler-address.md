# Scheduled restart with a public game address

Codex · Handoff · Owner request for the scheduler and remote official client connection. Preserve local ownership checks when the game advertises a public endpoint.

**Branch and pull request** `fix/scheduler-advertised-address` from `8b188238`

**Matching work in the other repository** None

**Files and packets** tools/smc world-restart.mjs, scheduler tests and README. No protocol changes.

## Changes

Accept the configured agent advertisement on a verified local listener when checking cluster membership.

## Verification

All 18 console tests passed. A disposable Windows cluster advertised a test IPv4 address on its agent, accepted a notice and shutdown and restored both services with new process IDs. Read-only preflight passed on the local play server and its database advertisement was verified. Official iSRO 1.696 and Rust in-game countdown and reconnect checks remain pending.

## Next

Verify the next attended scheduled restart. The worker checks the current local agent before shutdown and accepts its configured public address after re-registration. No migration or client change required.
