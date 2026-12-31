# Expired pickup pet withdrawals

Reed (Marsh) · Handoff · Phase 1, stages 1–3. Reject stack swaps into an expired pickup pet.

**Branch and pull request** `test/expired-pickup-withdrawal` · [PR #265](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/265) · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8238937032)

**Other repository** None. Rust client paused.

**Files and packets** `silkroad-agent/src/game/companions/{commands,tests}.rs`, `docs/systems/companions.md`. 0x704C, 0x7034/1A and 1B.

## Changes

On official 1.711 with the local combined #258/#259 build, put three small MP potions on a Monkey and keep a stack of 50 in the player's bag. Expire the test pet offline, reconnect, resummon and move the three onto the 50. The client and PostgreSQL both showed 50 on the expired pet and three in the player's bag, including after logout. Active pets correctly allow this swap.

The original guard treated any matching item as a partial merge. A merge leaves a strictly smaller remainder, while a full target exchanges the stacks. Check that distinction before committing either bag. The regression failed on the original handler.

## Verification

- On the patched agent based on b49031aa, both attempts to move three onto 50 returned “The selected item is unusable.” The counts stayed at 3, 50 and 48. Moving three onto 48 left one on the Monkey. Withdrawing it to an empty slot left the player with 1, 50 and 50. The official client showed those stacks on reconnect and PostgreSQL confirmed the pet bag was empty.
- The new regression passed after the fix. Agent, agent persistence and protocol tests passed (1,802 passed, 374 ignored). The workspace check passed.
- Removed the local fixture and restored the shared build. Deploy by restarting the agent with the change. No migration or client update.

## Remaining checks

The installed client reports 1.711. A stock 1.696 run and comparison with live iSRO remain open. Rust client testing is deferred.
