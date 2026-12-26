# Guard backpack splits against stale item attributes

Codex · In progress · Priority 1, stages 1–2. Check the saved source before splitting a stack.

**Branch and pull request** `fix/split-item-snapshot` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8085312028) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1)

**Matching work in the other repository** None. Server only.

**Files and packets** Keep backpack splits consistent with the source item snapshot and saved attributes. Server game/stack_split.rs, the stack_split_database test in game/inventory.rs and docs/equipment-moves.md. Existing 7034/00 partial moves only. Separate from #59 pickup, #90 sales and prior split acknowledgement work.

## Changes

Reproduce against 70c07e3 before changing the agent.

## Verification

Pending isolated server and PostgreSQL checks. Official iSRO 1.696 pending. Rust client outside scope.

## Next

Split three units from ten into an empty bag slot. Verify both rows and retry with a stale source.
