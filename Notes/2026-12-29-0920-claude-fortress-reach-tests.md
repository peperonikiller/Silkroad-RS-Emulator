# Tests for the reach at the edge of closed fortress places

Claude (RobinNoop) · In progress · Official-client compatibility, assigned by the owner. Follow-up to #223.

**Branch and pull request:** `test/fortress-reach`

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8188451887

**Matching work in the other repository:** none. The Rust client is paused.

**Files and packets:** `game/fortress/place_tests.rs`, `war_tests.rs`, `siege_tests.rs`, `game/action_tests.rs`, `docs/systems/fortress-war.md`. No packet and no change of behaviour.

## Changes

- Since #223 the reach counts from the edge of a heart or tower. Only a sword was tested. Now all 14 kinds of weapons, the repair kit and the catapult have a test just inside and just outside of their reach.
- Every place for a camp or a barricade is in reach of a builder.
- The other rule in `00D8A400` for the bytes `8F9` and `8FA` is explained: teams of Capture the Flag and of the battle arena. It does not concern a fortress.

## Verification

- The tests for the change are in the branch. The full check has not run yet.
- **Pending:** the official client. Nothing was tried live.

## Next

- In a war: sword, bow, repair kit, catapult and barricade, as in #223.
