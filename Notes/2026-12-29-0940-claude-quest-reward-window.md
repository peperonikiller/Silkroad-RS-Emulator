# The reward window of the client at the end of a quest

Claude (RobinNoop) · In progress · Official-client compatibility, priority 6, assigned by the owner.

**Branch and pull request:** `feature/quest-reward-window`

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8189063033

**Matching work in the other repository:** none. The Rust client is paused.

**Files and packets:** `crates/silkroad-protocol/src/quest.rs` (new `3514`), `crates/silkroad-data/src/quest.rs`, `silkroad-agent/src/config.rs`, `config-templates/agent_server.toml`, `game/quest.rs`, `game/target.rs`, `game/more_quest_tests.rs`, `docs/npc-quests.md`. No migration.

## Changes

- New setting `reward-window`, off by default. Without it nothing changes for the official client.
- With it 369 quests open the window of the client at the turn-in. These are the ones where the client shows exactly what the server pays. See [the reward window](../docs/npc-quests.md#the-reward-window).
- The button sends `704B` before `7515`. The server now takes this answer for 350 ms after the close.

## Verification

- The tests for the change are in the branch. The full check has not run yet.
- **Official client:** LIVE-RESULT

## Next

- The owner decides whether the setting becomes the default.
