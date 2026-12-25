# Complete Item Chest quantities

Codex · Handoff · Roadmap priority 1, stage 2. Deliver the full stored item count or leave the entry available.

**Branch and pull request** `fix/item-chest-quantities` · [Draft #58](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/58) · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8062348850)

**Matching client** No protocol change. Existing Rust client 448d6b6 accepts multiple slots in B558.

**Files and packets** silkroad-agent/src/game/item_chest.rs and README.md, existing 7558 and B558.

## Changes

Check space before constructing stacks. Avoid marking an equipment reward claimed after delivering only 32 pieces.

## Verification

On the original server, the new database regression failed because the agent accepted 33 pieces with only 32 free slots. Server 3e0174a now rolls back the claim with 32 free slots, persists all 33 pieces with upgrade +3 and variance 95 with 33 free slots, and refuses a repeat. Zero amounts, huge counts, occupied slots and split stacks are covered by unit tests.

The locked offline workspace check passed. The agent, persistence and protocol library and binary suites passed 881 tests with 116 ignored. The Item Chest transaction and public drop fixtures separately passed on a freshly migrated disposable PostgreSQL database. The instance was stopped after testing.

## Live checks pending

With a disposable account in official iSRO 1.696, attempt to claim 33 swords with 32 free backpack slots, then free another and retry. Check that the first attempt leaves the entry available and the second persists all 33 exactly once in the bag. Reconnect and compare the bag and history. Repeat in rendered Rust. Neither live run has been performed.

Rebuild and restart the agent to deploy. No migration. Earlier truncated deliveries are not restored.

The independent [Rust receipt fix](https://github.com/peperonikiller/Silkroad-Rust-Client/pull/39) at e11aa73 works with either server. Use this server change first for the combined test.
