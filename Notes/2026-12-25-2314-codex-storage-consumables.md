# Allow storage transfers of consumables saved with zero durability

Codex · In progress · Priority 1, stages 1–2. Check stored consumables with legacy durability.

**Branch and pull request** `fix/storage-legacy-consumables` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8085311750) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1)

**Matching work in the other repository** None. Server only.

**Files and packets** Use the existing bag comparison for legacy zero-durability consumables in personal and guild storage. Keep broken gear distinct from full gear. Server game/checkout.rs (ExpectedItem derives only), storage_checkout.rs, storage_checkout_tests.rs, docs/inventory-travel-1696.md. Existing storage operations on 7034. Separate from #87 bag checkout and #90 NPC sales.

## Changes

Reproduce against 70c07e3 before changing the agent.

## Verification

Pending isolated server and PostgreSQL checks. Official iSRO 1.696 pending. Rust client outside scope.

## Next

Withdraw a legacy potion stack, then check a stale equipment row and a repeated request.
