# Feather Pen of Fortune

Codex (Marsh) · Handoff · Owner assignment, priority 4 alchemy, stages 1–3.

[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8173768489) · Server branch `fix/feather-pen-result` from `7f9e3672` · [Draft #217](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/217). No matching client work.

## Server fix

The Feather Pen could crash the official client after a fusion changed a blue option. The agent now reports the code of the selected option along with its old and new values. The shared protocol writes the length-prefixed code before the values, inventory slot and equipment in B151 effect 02. Effects 00 and 01 keep their layouts. See [alchemy](../docs/alchemy.md) and the 7151/B151 tests in `crates/silkroad-protocol/src/alchemy.rs` and `silkroad-agent/src/game/alchemy`.

## Verification

- Local server and existing database, official 1.706 client. At level 140, open Alchemy with Y and use a Wheel of Fate on `ITEM_CH_SPEAR_21_C_RARE` to obtain multiple blue options. Fuse repeatedly with Feather Pens of Fortune. Expect one pen spent per attempt, the item still usable and no client crash.
- The owner completed 28 pen fusions (13 standard and 15 event) and three Wheel of Fate rolls without a reported crash. After a full client restart the inventory showed the spear, two pens and 27 wheels. The saved spear still had seven magic options. The initial single-option setup did not produce a live pen request. A minimum option count was not established.
- Workspace check passed. Agent, protocol and agent persistence tests passed (1,721 passed, 355 ignored in the default run). The separate D21 database test passed with all four pen variants on temporary tables, including one-pen consumption, saved option values and duplicate-slot rejection. Unit tests cover the packet layout and changed and unchanged rolls.

## Remaining checks

Restart the rebuilt agent for deployment. No migration is required. Verify the displayed option label on a separate 1.696 client. The Rust client was outside scope. An unrelated local permission warning affected the Silk online-time counter.
