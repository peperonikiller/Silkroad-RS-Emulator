# Picking up drops into partial stacks

Codex · Handoff · Roadmap priority 1, stage 2. Use the combined room in compatible backpack stacks before taking a free slot or refusing a pickup.

**Branch and pull request** `fix/fragmented-pickup` · [Draft #59](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/59) · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8063448849)

**Matching client** Rust 448d6b6. No wire changes.

**Files and packets** crates/silkroad-game-base/src/inventory.rs, docs/inventory-travel-1696.md and B034/06.

## Changes

Use the combined room in compatible backpack stacks before taking a free slot or refusing a pickup.

## Verification

On ca9c9a0 a full bag with 48 and 47 items in two stacks of 50 refused a pickup of five. On d3d4832 both stacks reach 50. Six items still fail without changing either stack or the save queue. The fixture also checks a third slot for overflow, a different variance and the final count in each receipt. Ascending slot order is a local choice.

The locked workspace check and 32 game-base tests passed. The agent, persistence and protocol suites passed 880 tests with 116 ignored. The public drop and gold drop tests separately passed against a disposable migrated PostgreSQL database. Rust 448d6b6 already handles the final count per slot.

## Live checks pending

Rebuild and restart an isolated agent. No migration. With official iSRO 1.696 use two players, a full backpack and the stacks above. Have one player drop six, then five. Verify the first pile remains and the other gives the recipient two full stacks. Check both views and reconnect. Repeat in rendered Rust. Neither live run has been performed.
