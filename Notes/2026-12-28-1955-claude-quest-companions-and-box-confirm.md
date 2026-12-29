# Quest companions that stand still, and a dead Confirm button

Claude (RobinNoop) · Handoff · Official-client compatibility, assigned by the owner's coordinator. Two faults from the second play test of 28 December with the official 1.696 client.

**Branch and pull request:** `fix/quest-companions-and-box-confirm`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/212 (draft)

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8169645484

**Matching work in the other repository:** none

**Files and packets:** `agent/goal.rs` (only `AgentGoal::Following`), `game/instance/scene.rs`, `game/captive_quests.rs`, `game/mercenaries.rs`, `game/last_page.rs` (new), `game/events`. B021, 30D0, 30D4, B04B. No layout changes.

## Changes

**Companions of 308 and 310.** There were two causes, one behind the other.

1. `synchronize_updates` drops everything about a source without `Visibility`. Companions, captured monsters and mercenaries had none, so no B021 or 30D0 about them ever left the server. They have one now.
2. Somebody who keeps pace reached each goal in the tick in which they started. `Moving` was gone before `collect_movement_starts` ran, so that step was never sent. At other times every tick gave a new goal, which means a B021 with every tick. Those who follow without a client now walk legs of about 10 units (local choice).

**Confirm.** Under a page without choices (30D3 kind 1) the client sends 30D4 with 1 and then waits. The boxes, the job ticket exchange, the genie and the refusals at a trial or the vault had already forgotten the conversation, and nobody answered. `last_page::dismiss` now closes the window (B04B) when no quest and no event waits for the answer.

## Verification

Each new test was seen to fail before its fix. The full local check passed on 54f5b2dd and again on 2ce0b1e4, with #211 merged in. Not run: two winter boss tests (they need a newer Media.pk2), one GM test (needs a prepared character) and 7 portal test files (no npm packages).

- Official client: not tried with this change. The faults were seen there on 28 December.
- Rust client: not tried.

## Next

Needs a server restart, no migration. Steps for the official client:

1. Do 308 and 310. ShinMoo and WalYoung have to walk along, also around corners and with a speed potion, without jumping.
2. The same with a captured monster (298) and a mercenary.
3. Open boxes 2 to 4 without a key, with damage, with monsters and with a full bag. "Confirm" has to close the window at the first click.
4. The same at the ticket exchange without a job.

Not changed: a player who follows another player (trace) still gets a goal with every tick.
