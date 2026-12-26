# Preserve saved equipment condition on a stale drop

Codex · In progress · Roadmap priority 1, stages 1–3. Distinguish broken equipment from fully repaired equipment before committing a public bag drop.

**Branch and pull request** `fix/drop-durability-check` · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8081641795)

**Matching client work** None. Server only.

**Files and packets** Silkroad-RS-Emulator, silkroad-agent/src/game/public_drop.rs, inventory.rs tests and docs/inventory-travel-1696.md. Player ground drops 7034/07. Separate from pickup in #59.

## Changes

Distinguish broken equipment from fully repaired equipment before committing a public bag drop.

## Verification

Pending a live 1.696 comparison on a disposable character.

## Next

Verify a matching drop, stale equipment, and saved condition after reconnect.
