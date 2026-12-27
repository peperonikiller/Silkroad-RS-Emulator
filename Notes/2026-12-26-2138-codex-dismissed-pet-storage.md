# Dismissed pets in account storage

Codex · Handoff · Priority 1, stage 2. Transfer a dismissed pet with its scroll and bag between characters of one account.

**Branch and pull request** `feature/dismissed-pet-storage` · [Draft #139](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/139) · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8111014679) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1) · Base #136

**Matching work in the other repository** None. Server only.

**Files and packets** Agent chest, inventory, checkout, companions, schema guard, migration and companion docs. Personal 7034/02 and 03.

## Changes

Move ownership and the scroll together in the existing storage transaction. Keep guild transfers, active pets and transport cargo out.

## Verification

The isolated local agent accepted connections against a fresh migrated PostgreSQL database. Workspace check, 1,295 enabled server tests, 35 game-base tests and five opt-in storage tests passed. The checkout test with 1.696 data rejected an active pet, a foreign character and duplicate writes. A named pickup pet and three units of its bag item survived deposit, withdrawal on a second character and database reload. A separate rolled-back check on the migrated schema preserved the stored pet after deleting the depositor and removed the pet and bag on account deletion.

## Next

Merge #136 first and retarget this branch to main. Apply `20261231173000_account_pets.sql` and restart the agent. Official iSRO 1.696 verification pending. With companions enabled, dismiss a named pickup pet holding items, deposit its scroll, switch to another character on the account, withdraw, summon and check its name and bag again after reconnecting. Client restrictions may prevent the request. Rust client outside scope.
