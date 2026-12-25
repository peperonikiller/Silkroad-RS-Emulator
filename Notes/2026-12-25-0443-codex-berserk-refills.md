# Berserk regeneration potions

Codex · In progress · Roadmap priority 1, stage 2. Fill the gauge once from an eligible backpack potion. Store the five points and consumed unit in the same transaction.

**Branch and pull request** `fix/berserk-refills` · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8063814711)

**Matching client** Rust 448d6b6. No wire changes.

**Files and packets** game/hwan.rs, game/inventory.rs, game/checkout.rs, game/progress_checkout.rs, silkroad-data item timers, tests and documentation. 704C, B04C and 304E.

## Changes

Fill the gauge once from an eligible backpack potion. Store the five points and consumed unit in the same transaction.

## Verification

Pending automated checks, official iSRO 1.696 and Rust playtests and reconnect.
