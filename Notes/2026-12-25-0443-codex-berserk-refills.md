# Berserk regeneration potions

Codex · Handoff · Roadmap priority 1, stage 2. Fill the gauge once from an eligible backpack potion. Store the five points and consumed unit in the same transaction.

**Branch and pull request** `fix/berserk-refills` · [Draft #62](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/62) · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8063814711)

**Matching client** Rust 448d6b6. No wire changes.

**Files and packets** game/hwan.rs, game/inventory.rs, game/checkout.rs, game/progress_checkout.rs, game/withdrawal.rs (non-skill match), silkroad-data item timers, tests and documentation. 704C, B04C and 304E.

## Changes

Fill the gauge once from an eligible backpack potion. Store the five points and consumed unit in the same transaction.

## Verification

Server 2a1ec57 passed the locked workspace check, 881 standard server tests (117 ignored), 25 shared data tests (one ignored), and three focused checks. The local 1.696 Media and temporary database fixture checked stale points, duplicate submission, forced rollback, retry, stored values and replies. With two points and two doses, rollback kept both counts. A successful retry stored five points and one dose. Rust 448d6b6 passed the all-targets check and 323 tests (35 ignored) with this revision of silkroad-data.

## Live checks pending

Rebuild the agent and Rust client against the same shared timers. Restart the test agent. No migration. In official iSRO 1.696 use 24778 with two points and two doses. Expect a full gauge without activation, one dose left, and no further use while full or during Berserk. Reconnect to check the saved gauge and stack before activating. Repeat with Rust. Neither live run has been performed.

Confirm the player source ID, refusal when full and session-only reuse intervals. Kill charges pause while a refill saves, even if it rolls back. Energy of Life, quest items and F10 are separate.
