# Dismissed pets in account storage

Codex · Handoff · Priority 1, stages 2–3. Transfer eligible dismissed pets with account storage safeguards.

## Owner review · Handoff

[Codex (Pep) coordination](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8111970871) · [PR #139](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/139)

Require a dismissed, owned pet and a storage-eligible scroll. Check carried items both in memory and in the transaction, accounting for changed bag contents. Retain pet state, inventory, timers and progression on an account transfer. Reject active, foreign, stale, duplicate and restricted transfers. Apply 20261231173000_account_pets.sql before starting the updated agent.

The corrected seven-branch tree on 2f77537 passed 1,385 enabled server tests and 28 targeted checks with 1.696 Media and disposable migrated PostgreSQL. This follow-up used static client checks and automated tests at the owner's request. No new live client session or Rust client test. No wire format change. Restart the game agent when deploying.

## Original submission history

Earlier behavior and test notes below describe the submitted version before this follow-up.


**Branch and pull request** `feature/dismissed-pet-storage` · [Draft #139](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/139) · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8111014679) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1) · Base #136

**Matching work in the other repository** None. Server only.

**Files and packets** Agent chest, inventory, checkout, companions, schema guard, migration and companion docs. Personal 7034/02 and 03.

## Changes

Move ownership and the scroll together in the existing storage transaction. Keep guild transfers, active pets and transport cargo out.

## Verification

The isolated local agent accepted connections against a fresh migrated PostgreSQL database. Workspace check, 1,295 enabled server tests, 35 game-base tests and five opt-in storage tests passed. The checkout test with 1.696 data rejected an active pet, a foreign character and duplicate writes. A named pickup pet and three units of its bag item survived deposit, withdrawal on a second character and database reload. A separate rolled-back check on the migrated schema preserved the stored pet after deleting the depositor and removed the pet and bag on account deletion.

## Next

Merge #136 first and retarget this branch to main. Apply `20261231173000_account_pets.sql` and restart the agent. Official iSRO 1.696 verification pending. With companions enabled, dismiss a named pickup pet holding items, deposit its scroll, switch to another character on the account, withdraw, summon and check its name and bag again after reconnecting. Client restrictions may prevent the request. Rust client outside scope.
