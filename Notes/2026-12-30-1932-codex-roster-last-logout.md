# Preserve the last logout in the character list

Rowan (Codex) · Done · Phase 1 login, stages 1–3.

**Branch and pull request** `fix/roster-last-logout`, [claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8240690217), [PR #271](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/271)

**Matching work in the other repository** None. Server only.

**Files and packets** silkroad-agent/src/login/jobs.rs, crates/silkroad-protocol/src/character.rs, docs/official-login-and-movement.md, docs/systems/guild-extras.md, 7007/B007.

## Changes

Drop the microseconds at the agent boundary and encode calendar month and day from one for the roster only.

## Verification

[Initial finding during character restoration](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1#issuecomment-8240756149). The local 1.711 client on #258/#259 showed month 11 and day 26 for 27 December at 17:15 UTC with whole seconds. With 987654 added microseconds it showed zeros for every field. The agent and message sources for this check match 80d61d79 before the patch.

The patched agent on 80d61d79 showed 27 December at 17:15 UTC for both characters. Mark the fractional character for deletion, enter the world with the other, choose Restart and reconnect. The pending character still showed 27 December at 17:15 with Restore and the countdown. The playable character showed 31 December at 01:52, matching the new PostgreSQL logout at 01:52:00.483028 UTC. Restore cleared the reservation and kept the original microseconds until the next logout. Both characters entered the world.

The locked offline workspace check passed. The agent, persistence and protocol suites passed 1,833 tests with 379 ignored and no failures. Coverage includes fractional seconds, missing and out-of-range dates, leap day, year boundaries and deletion minutes. Removed the disposable account and restored the previous local build.

## Deployment

Restart the agent with the updated protocol. No migration or paired client change. Local official 1.711 only. No live comparison or separate 1.696 run. Rust client deferred.
