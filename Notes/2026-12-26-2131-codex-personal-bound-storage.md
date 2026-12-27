# Allow bound items and the requested event items in account storage

Codex · Handoff · Priority 1, stages 2–3. Enforce 1.696 storage permissions and allow eligible sealed runes.

## Owner review · Handoff

[Codex (Pep) coordination](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8111970871) · [PR #136](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/136)

Honor the official storage bit in both directions, including a bag item moved by a withdrawal swap. Limit the personal quest-family exception to the three storage-enabled sealed runes. Keep protected gear, the Unicorn Balloon, Pink Pig starter scroll and quest items restricted. Keep guild storage separate.

The corrected seven-branch tree on 2f77537 passed 1,385 enabled server tests and 28 targeted checks with 1.696 Media and disposable migrated PostgreSQL. This follow-up used static client checks and automated tests at the owner's request. No new live client session or Rust client test. No wire format change. Restart the game agent when deploying.

## Original submission history

Earlier behavior and test notes below describe the submitted version before this follow-up.


**Branch and pull request** `fix/personal-bound-storage` · [Draft #136](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/136) · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8110897358) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1)

**Matching work in the other repository** None. Server only.

**Files and packets** silkroad-agent/src/game/{chest,storage_checkout,storage_checkout_tests}.rs, docs/inventory-travel-1696.md, 7034/02 and 03.

## Changes

Allow bound bag items, Unicorn Balloon and Sealed Reinforcement Rune. Reject actual quest items. Preserve guild restrictions in both directions.

## Verification

The local agent started and accepted connections on migrated PostgreSQL. The workspace check, 1,294 enabled server tests, 35 game-base tests and four opt-in storage tests passed. Deposit, reload and withdraw 24610, 19611, 38362, 35141, 36249 and 40583. Each persisted once. Replay and guild transfers failed. Quest items 2200 and 10128 stayed out. See [steps](../docs/inventory-travel-1696.md#personal-and-guild-storage).

## Next

Restart the agent, no migration. Official 1.696 UI pending, especially when the Media storage bit is clear. Rust client outside scope. Dismissed pet transfers are separate.
