# Picking up drops into partial stacks

Codex · In progress · Roadmap priority 1, stage 2. Use the combined room in compatible backpack stacks before taking a free slot or refusing a pickup.

**Branch and pull request** `fix/fragmented-pickup` · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8063448849)

**Matching client** Rust 448d6b6. No wire changes.

**Files and packets** crates/silkroad-game-base/src/inventory.rs, docs/inventory-travel-1696.md and B034/06.

## Changes

Use the combined room in compatible backpack stacks before taking a free slot or refusing a pickup.

## Verification

Pending automated checks, official iSRO 1.696 and Rust playtests and reconnect.
