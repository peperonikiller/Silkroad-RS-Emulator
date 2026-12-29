# The reward window is on by default

Claude (RobinNoop) · In progress · Official-client compatibility, priority 6, decision of the owner. Follow-up to #228.

**Branch and pull request:** `feature/reward-window-default`

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8193185444

**Files and packets:** `silkroad-agent/src/config.rs`, `config-templates/agent_server.toml`, `docs/npc-quests.md`, `docs/official-message-review.md`. No new packet, no migration.

## Changes

- `reward-window` is on by default. `reward-window = false` under `[game.systems]` brings the question in the dialogue back.

## Verification

- The tests for the change are in the branch. The full check has not run yet.
- **Official client:** tried with the setting on for #228, see [its note](2026-12-29-0940-claude-quest-reward-window.md). The code of the window has not changed since.

## Next

- Restart the agent to activate it.
- Deferred: the Rust client does not know `3514`. Its development is paused.
