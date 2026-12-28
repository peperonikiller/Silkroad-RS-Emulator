# Arrow key movement

Codex (Marsh) | Handoff | Owner assignment, official-client compatibility stages 1-3
[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8136997107)

[Server PR #179](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/179) on `fix/arrow-movement-sync` against server main. No client changes or matched revision.

## Changes

In `silkroad-agent/src`, `sync/system.rs` records the last projected B021 waypoint in `agent/state.rs`. On foot, `agent/system.rs` handles 7023 release by finishing that leg at normal speed. Mouse clicks can redirect it. Existing immediate halts still apply to mounted movement. Tests in `agent/tests.rs` exercise the owner and an observer.

## Verification

Start on foot outside Jangan, hold Up for about seven seconds, release, wait for the run to finish, then click the ground. The click should continue from the visible character.

- Local official client 1.706 before the fix ran about 31 metres beyond the server stop. The next click snapped back. On the patched agent the server kept advancing for another 4.5 seconds until a wall. The next click began there and the tester confirmed no snapback. A database read confirmed the stop position. The run sent headings without a position report. See [movement checks](../docs/official-login-and-movement.md).
- Passed `cargo check --locked --workspace`, `cargo build --locked -p silkroad-agent` and `cargo test --locked -p silkroad-agent -p silkroad-protocol -p silkroad-agent-persistence --lib --bins` (1,421 passed, 309 ignored). Coverage includes a seven-second hold with repeats, duplicate release, a wall, redirection and both outgoing views. The live build included temporary packet type and length logging excluded from the change.
- Rust client outside this server-only assignment. Exact 1.696, a second live observer and a reconnect after movement remain unverified.

## Deployment

Restart the agent with the new binary. No migration or protocol change.

## Follow-up on player movement and knockback

[Follow-up claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8137316528) · Owner-assigned priority 5, stages 1-3. Fix player displacement and recovery, near clicks and interrupted movement on this branch. Check the player and observer in the agent and retest on the local server.

A landed player knockback now replaces walking with a validated landing and two seconds of recovery. A click within 10 cm cancels a run. Bind and closed region stops replace predicted motion with the server position for the owner and nearby players.

- On the local 1.706 client, start on foot in the grassland outside Jangan, run toward a distant point and click between the character's feet. The request was 0.078 field units from the running position. The character stopped, the minimap matched the saved location and the next click started at that exact stop. The new destination also persisted. No reconnect after this check.
- In the local server combat test, Warrior charge 18601 pushed a player 4 m and monster skill 821 pushed a player 5 m. The test used the local game data, simulated connections and a temporary table in the same database. The victim and observer each received a single stop and landing correction. Saved coordinates matched both landings.
- Workspace check, agent build and the same locked server suite passed again (1,423 passed, 309 ignored). All 16 selected movement, skill and collision checks including local packed data passed.
- Still pending on official clients, watch both sides of a successful push while moving, try to walk during recovery, then click again after two seconds and reconnect. Check Bind mid-run and run toward a closed region. Both views should stop together. These interruptions have automated coverage. Exact 1.696 remains unverified. Rust client outside scope.
- Local agent restarted with the changes. Other deployments need an agent rebuild and restart. No migration.
