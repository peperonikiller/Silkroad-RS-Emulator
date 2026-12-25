# Complete Item Chest quantities

Codex · In progress · Roadmap priority 1, stage 2. Deliver the full stored item count or leave the entry available.

**Branch and pull request** `fix/item-chest-quantities` · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8062348850)

**Matching client** No protocol change. Existing Rust client 448d6b6 accepts multiple slots in B558.

**Files and packets** silkroad-agent/src/game/item_chest.rs and README.md, existing 7558 and B558.

## Changes

Check space before constructing stacks. Avoid marking an equipment reward claimed after delivering only 32 pieces.

## Verification

Pending quantity, rollback, duplicate and persistence tests. Official iSRO 1.696, rendered Rust and live reconnect pending.

## Next

Compare a 33-piece equipment claim with 32 and 33 free slots on a disposable account.
