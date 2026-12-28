# Last small gaps to the official client

Claude · Handoff · Assigned by the owner, server behavior read from the 1.696 client. Five small differences: the 20 seconds after a fight, summon flowers in a fortress war, the notice for bonus experience, the reason for a refused berserk, and the answer for a job alias outside ASCII.

**Branch and pull request:** `fix/last-small-gaps`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/200 (draft)

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8151111449

**Matching work in the other repository:** none

**Files and packets:** `game/logout.rs`, `game/jobs`, `game/companions`, `game/inventory.rs`, `game/action.rs`, `game/flowers.rs`, `game/hwan.rs`, `game/events/seasonal.rs`, `B034`, `B04C`, `B070`, `300C`, `B0A7`, `7533`

## Changes

- **After a fight.** For 20 seconds after the last blow, given or taken, a job outfit stays on (`1848`), scrolls call no horse, transport or pet (`1878`) and the two job instruments call nothing (`3028`). The time is the one that boarding already used. Putting an outfit on and pets that return after a journey are not affected.
- **Flowers.** Refused inside a fortress while its war goes on (`18EE`). The scroll is kept.
- **Bonus hour.** `300C` kinds `0C0E` and `0C0F` with 3 tell everybody in the world when the bonus of the winter event starts and ends.
- **Berserk.** `B0A7` with 5 when a transformed player with a full gauge asks. Auto hunt no longer asks then. `B04F` stays unsent, because its texts are only about riding.
- **Alias.** Bytes that are no UTF-8 are read, and the answer is `9013`.

The client addresses are in the pages under `docs/systems` and in `docs/official-message-review.md`.

## Verification

Full check of `1f2e68d4`, which includes #187, #198 and #199: all passed, 1839 tests in the normal run, 351 with game data or database, 12 scenarios. The new tests for refusals, notices and the alias failed before the change.

Not run: two tests that need a newer Media.pk2 with the winter bosses, one that needs a prepared GM character and seven portal test files without their npm packages.

Official client: not run. Rust client: not affected and not run.

## Next

Restart with the new build, no migration. Try in the official client:

1. Hit a monster near a town, run in and take off the job outfit, then use a horse, a transport and a pet scroll. Each must show its text for 20 seconds and work afterwards.
2. Use a flower scroll inside a fortress during a war.
3. Use a Death Essence and press the full berserk gauge.
4. Take a job alias with Cyrillic or accented letters.
5. Reach the Snowflake goal and wait an hour for both banners.
