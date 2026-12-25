# Respect the non-repairable equipment option

Codex · In progress · Roadmap priority 1, stages 1–3. Check MATTR_NOT_REPARABLE against the official 1.696 repair UI and keep prohibited charges out of checkout.

**Branch and pull request** `fix/nonrepairable-gear` · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8079046075)

**Matching client work** None. Server only.

**Files and packets** silkroad-agent/src/game/inventory.rs, alchemy/stones.rs, repair tests and docs/npc-merchants.md. NPC repairs and portable hammer.

## Changes

Check MATTR_NOT_REPARABLE against the official 1.696 repair UI and keep prohibited charges out of checkout.

## Verification

Pending official client and database checks.

## Next

Compare the official interaction and saved state on a disposable host.
