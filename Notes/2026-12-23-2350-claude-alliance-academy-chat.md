# Alliance and academy chat

Claude · Handoff · Priority 1, server first. The official client can write to its alliance and its academy, which the server refused.

**Branch and pull request:** `wip/sys-chat`, merged into the shared pull request by the lead

**Matching work in the other repository:** none. The shared chat types only gained two error codes

**Files and packets:** `chat/channels.rs`, `chat/system.rs`, `chat/guild.rs`, `chat/guild_extras/guard.rs`, `game/academy/mod.rs`, the protocol modules `chat` and `guild_extras`. Kinds 11 and 16 of 7025, 3026 and B025

## Changes

- Alliance chat (kind 11) with the switch `guild-extras`, and academy chat (kind 16) with `academy`. While the switch is off, the writer gets the same failure as before.
- Alliance chat needs the guild right 4, which also gives titles. At most 12 members can have it. A guild with more keeps them.
- Kind 18 still answers with a failure. That it is the chat of the union party is likely but not proven. See `docs/systems/party_extras.md`.
- The layouts of the block list, union party, academy and name change messages were compared with the client again, for jump tables that start at 1 and for the encoding of texts. Nothing had to change.

## Verification

- `silkroad-agent`: 406 tests passed, 71 ignored. `silkroad-protocol` with `v657`: all passed. The `full_schedule` test passed with the local media archive. `cargo check` passed for the workspace, and for the agent with and without the features `player-exchange` and `riding-horses`.
- The limit of 12 is tested without a database. The query that reads the stored rights was not run.
- Item links use the shared path of all channels and have no test of their own in these two.
- Nothing was tried with the official client or the Rust client.

## Next

- Run the last steps of the test scripts in `docs/systems/guild-extras.md` and `docs/systems/academy.md` with the official client.
