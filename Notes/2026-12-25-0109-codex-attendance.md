# Fortnightly attendance

Codex · Handoff · Owner assignment. Server schedule for iSRO 1.696.

**Branch and pull request:** feature/fortnight-mall-rewards

**Matching work in the other repository:** None. Rust client deferred by owner.

**Files and packets:** Agent attendance schedule and world data, spawn 3013 and 74DD/B4DD.

## Changes

Five rewards rotate every other Monday UTC. The server reads the Silk cost, quantity, name and icon from the installed Media.pk2 and filters the pool to supported single-item mall bundles. See docs/attendance.md for tiers and deployment. This branch builds on 5036b13 for issue #47.

## Verification

Tested with iSRO 1.696 data and a disposable PostgreSQL database. All 693 default agent tests passed, 114 ignored. The extra pack and database tests checked 12 rotations, monotonic prices, account isolation, rollback, out-of-order claims, duplicate requests and rollover. Applied the legacy upgrade twice to a test fixture. The active gift moved once and the expired gift stayed out of the chest.

The isolated official protocol test with -Party -Attendance verified all five spawn entries, daily check-in, reconnect, list, claim, repeat rejection and one matching Item Chest record for the 1,000-unit day-one HP package. No graphical in-game redemption or Rust client test ran.

## Next

Apply migration 20261230000001 with the old agent stopped and restart on the matching build. Confirm the five icons and bundle quantities after signing in through the official client. No live deployment yet.
