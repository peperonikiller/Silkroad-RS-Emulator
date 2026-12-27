# Faster Auto-Hunt

Claude · Handoff · Assigned by the owner, server share built and tested, a try in the official client is pending. Shorten the idle time between two items and two monsters.

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8112036594

**Branch and pull request:** `feature/faster-auto-hunt`, [pull request 150](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/150)

**Matching work in the other repository:** none. The waits in the Rust client's own loop are listed below for its developer.

**Files and packets:** `agent/system.rs` (`pickup`), `agent/goal.rs`, `agent/state.rs`, `config.rs`, `game/pace_tests.rs`, `config-templates/agent_server.toml`, `docs/automation.md`. No packet layout changes. `B074` timing changes for pickups.

## Changes

- A pickup held the character for a fixed second. It is now `pickup-delay-ms` under `[game]`, 550 by default and kept between 100 and 1000. The animation of the client lasts 533 ms. The value is a local choice.
- One pickup request is one attempt. Refused drops (claimed, in another copy, quest items, a failed gold save, shared loot nobody may take) were tried again every second and blocked the character. Only a busy bag is tried again now.
- The second `B074` at the end of an item pickup is left out when a newer command is already waiting, because it could end that command in the client. Gold and refusals send `B074` once, as before.
- A walk to a drop that somebody else took ends with `B074`. It ended without an answer.
- Attacks are unchanged. The server queues the next target and has no idle time of its own.

## Verification

- `game/pace_tests.rs`: 6 of 6 pass, two of them with the packed game data. They cover the length of the hold and its bounds, refusals, a full bag, a drop taken by somebody else, and two clients that ask for ten drops in every frame. Each drop is picked up once.
- 373 tests on agents, pickups, drops, loot, events, jobs, instances, companions, quests, parties and the full schedule ran together: 351 passed. 18 of the others need a database that was not available. Three quest tests expect that no game data is loaded in the same process and pass without the rest. The last was a bound in the new pace test, corrected since.
- `cargo check --locked --all-targets` passes.
- Full run with a database on main `a7efb4d`: 1482 regular and 268 database tests, the mall test and all 12 scenarios of the script client passed. Not run: `gm_is_limited_to_the_selected_slot` and three portal test files.

The measurements, the settings and the waits inside the official macro are in [docs/automation.md](../docs/automation.md).

Official client: not tried. The macro timers were read from the executable only. Rust client: not tried, no change needed there.

## Next

- In the official client, hunt with pickup on, next to several drops of items and gold. Check the pose, the bag and gold after a reconnect, and that the character neither slides nor gets stuck. Do it once with a full bag and once with a drop of another player.
- If the pose is cut off, raise `pickup-delay-ms`. European characters were not checked. Only the two Chinese clips carry a pickup name in `Data.pk2`.
- Quest drops and specialty boxes hold the bag until they are saved. A save that takes longer than the hold now answers the next pickup with Busy, or CannotBePicked for a second quest drop, a little sooner than before.

No migration. The setting is read at start, so the agent needs a restart.

Waits in the Rust client (`origin/main` at `1c410c8`) that are worth shortening there. The values are suggestions and need a play test.

| Place | Now | Suggestion |
| --- | --- | --- |
| `hunt_runtime.rs:583` pause after each item request | 2 s | None. `loot.pending` already waits for the answer. Remember refused drops for about 10 s first, or they are requested again and again |
| `hunt_runtime.rs:422` tick | 200 ms | 50 to 100 ms. A new target takes two ticks, select and attack |
| `hunt_runtime.rs:239` after a finished cast | 450 ms | 50 to 100 ms. The server keeps the attack speed |
| `hunt_runtime.rs:165` after a refused action | 600 ms | 250 ms |
| `hunt_runtime.rs:128` avoiding a skipped target | 10 s | 10 s for obstacles, 2 to 3 s for other refusals |
| `hunt_runtime.rs:153`, `:171` retry of a refused skill | 5 s, 4 s | 1 to 2 s |
| `hunt_runtime.rs:398` after a buff | 750 ms | 200 ms. The pending cast already blocks |
| `hunt_runtime.rs:380` after a weapon swap request | 1 s | 200 ms. `swapping` waits for the answer |
| `hunt_runtime.rs:480` cast without an answer | 9 s | Cast time plus 2 s |
| `hunt_runtime.rs:544` target without a hit | 14 s | 8 s |
| `fight.rs:800` selection without an answer | 5 s | 2 s |
| `loot.rs:287` pickup without an answer | 18 s | 6 s |
