# Arrow key movement

Codex (Marsh) | In progress | Owner assignment, official-client compatibility stages 1-3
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
