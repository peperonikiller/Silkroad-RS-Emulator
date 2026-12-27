# Validate the ammunition returning to the off-hand

Codex · In progress · Priority 1, stages 1–3. Distinguish ammunition swaps from merges before checking the off-hand.

**Branch and pull request** `fix/offhand-stack-validation` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8109910039) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1)

**Matching work in the other repository** None. Server only.

**Files and packets** `silkroad-agent/src/game/{equipment,checkout_tests}.rs`, `docs/equipment-moves.md`, 7034/00 and B034/00.

## Changes

Check whether the inventory will actually merge the stacks before skipping the return slot check.

## Verification

Pending on the local server and PostgreSQL. Official iSRO 1.696 pending. Rust client outside this assignment.

## Next

Start with arrows left in slot 7 without a bow. Drag them onto another stack of the same ID with a different saved variance. Expect rejection without changing either stack. Repeat with a compatible stack and check the saved quantities.
