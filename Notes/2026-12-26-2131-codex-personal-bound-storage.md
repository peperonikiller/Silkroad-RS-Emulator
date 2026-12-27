# Allow bound items and the requested event items in account storage

Codex · Handoff · Priority 1, stage 2. Allow bound items and the requested event items in account storage

**Branch and pull request** `fix/personal-bound-storage` · [Draft #136](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/136) · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8110897358) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1)

**Matching work in the other repository** None. Server only.

**Files and packets** silkroad-agent/src/game/{chest,storage_checkout,storage_checkout_tests}.rs, docs/inventory-travel-1696.md, 7034/02 and 03.

## Changes

Allow bound bag items, Unicorn Balloon and Sealed Reinforcement Rune. Reject actual quest items. Preserve guild restrictions in both directions.

## Verification

The local agent started and accepted connections on migrated PostgreSQL. The workspace check, 1,294 enabled server tests, 35 game-base tests and four opt-in storage tests passed. Deposit, reload and withdraw 24610, 19611, 38362, 35141, 36249 and 40583. Each persisted once. Replay and guild transfers failed. Quest items 2200 and 10128 stayed out. See [steps](../docs/inventory-travel-1696.md#personal-and-guild-storage).

## Next

Restart the agent, no migration. Official 1.696 UI pending, especially when the Media storage bit is clear. Rust client outside scope. Dismissed pet transfers are separate.
