# Reject equipment moves larger than the source

Codex · In progress · Priority 1, stages 1–3. Check the requested count before a weapon change can stow the off-hand.

**Branch and pull request** `fix/equipment-source-count` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8110411950) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1)

**Matching work in the other repository** None. Server only.

**Files and packets** `silkroad-agent/src/game/equipment.rs`, `docs/equipment-moves.md`, 7034/00 and B034/00.

## Changes

Validate the requested count before planning either the direct move or a main-hand change with automatic stow. Preserve zero-count handling for equipment.

## Verification

Local agent and PostgreSQL retest pending. The 1.696 UI has no known way to request two bows from one. Rust client outside scope.

## Next

Try moving one bow from 19 to 6 with count two. Expect rejection, no changes after reconnect, then success for count one.
