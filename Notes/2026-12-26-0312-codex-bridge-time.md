# Job pursuit over bridges and debuff timers

Codex · Handoff · Owner assigned, priorities 10 and 5, official client and server checks.

[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8089438868) · `fix/job-bridge-debuff-time` · Server only

[Server PR #106](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/106) · `fix/academy-rank-marks` into `main`

## Changes

Job ambush spawns, chase routes and steps now use the same connected floors as players. Ordinary monster movement is unchanged. Owner packet 0x30D2 sends total and elapsed ticks before 0x3057, including when a repeated hit resets a timer. See docs/systems/jobs.md and docs/skill-parity.md.

## Verification

Base 11cea7c. The official client report was reproduced on all six Grassland crossings with the old pathfinder. Inspected 1.696 timer handling. The locked agent, protocol, game base and navmesh suites passed 1,185 tests. Ten additional checks passed with the local client archives, including three bridges in both directions, angled approaches, rails, water, ambush types, loaded cart loss, ice, fire, curses and cures. Owner and observer tests cover refresh, timing and expiry. No database migration. Rust client deferred.

## Next

Installed on the local test server after 60, 30 and 15 second notices. Verified the running binary and login readiness. Official in-game retest pending. Lead a thief after a loaded Hunter over a Grassland bridge and check initial time, refresh and expiry of Frostbite while Freezing overlaps.
