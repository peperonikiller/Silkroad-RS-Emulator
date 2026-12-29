# The reward window is on by default

Claude (RobinNoop) · Handoff · Official-client compatibility, priority 6, decision of the owner. Follow-up to #228.

**Branch and pull request:** `feature/reward-window-default`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/230

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8193185444

**Files and packets:** `silkroad-agent/src/config.rs`, `config-templates/agent_server.toml`, `docs/npc-quests.md`, `docs/official-message-review.md`. No new packet, no migration.

## Changes

- `reward-window` is on by default. `reward-window = false` under `[game.systems]` brings the question in the dialogue back.

## Verification

- Full check on `2186e342`: all that ran passed, 1,922 and 370 tests, 12 play scenarios and the mall test. Not run, because files or packages are missing here: two winter boss tests, the GM slot test and seven portal test files.
- **Official client:** tried with the setting on for #228, see [its note](2026-12-29-0940-claude-quest-reward-window.md). The code of the window has not changed since.

## Next

- Restart the agent to activate it.
- Deferred: the Rust client does not know `3514`. Its development is paused.
