# Allow bound items and the requested event items in account storage

Codex · In progress · Priority 1, stages 1–3. Allow bound items and the requested event items in account storage

**Branch and pull request** `fix/personal-bound-storage` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8110897358) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1)

**Matching work in the other repository** None. Server only.

**Files and packets** silkroad-agent/src/game/{chest,storage_checkout,storage_checkout_tests}.rs, docs/inventory-travel-1696.md, 7034/02 and 03.

## Changes

Allow bound bag items, Unicorn Balloon and Sealed Reinforcement Rune. Reject actual quest items. Preserve guild restrictions in both directions.

## Verification

Local server, PostgreSQL and official 1.696 checks pending. Rust client outside scope.

## Next

Compare the 1.696 item flags with the requested server rules and test persistence.
