# Dismissed pets in account storage

Codex · In progress · Priority 1, stages 1–3. Transfer a dismissed pet with its scroll and bag between characters of one account.

**Branch and pull request** `feature/dismissed-pet-storage` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8111014679) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1) · Base #136

**Matching work in the other repository** None. Server only.

**Files and packets** Agent chest, inventory, checkout, companions, schema guard, migration and companion docs. Personal 7034/02 and 03.

## Changes

Move ownership and the scroll together in the existing storage transaction. Keep guild transfers, active pets and transport cargo out.

## Verification

Local agent and PostgreSQL pending. Official UI pending. Rust outside scope.

## Next

Deposit, switch character, withdraw, verify the pet and its bag, then retry stale and foreign transfers.
