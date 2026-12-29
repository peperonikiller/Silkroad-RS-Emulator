# Tests for the reach at the edge of closed fortress places

Claude (RobinNoop) · Handoff · Official-client compatibility, assigned by the owner. Follow-up to #223.

**Branch and pull request:** `test/fortress-reach`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/227

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8188451887

**Matching work in the other repository:** none. The Rust client is paused.

**Files and packets:** `game/fortress/place_tests.rs`, `war_tests.rs`, `siege_tests.rs`, `game/action_tests.rs`, `docs/systems/fortress-war.md`, `silkroad-agent/examples/recovery_probe.rs`. No packet and no change of behaviour.

## Changes

- Since #223 the reach counts from the edge of a heart or tower. Only a sword was tested. Now all 14 kinds of weapons, the repair kit and the catapult have a test just inside and just outside of their reach.
- Every place for a camp or a barricade is in reach of a builder.
- The other rule in `00D8A400` for the bytes `8F9` and `8FA` is explained: teams of Capture the Flag and of the battle arena. It does not concern a fortress.
- The recovery scenario `-MonsterSync` failed on main since #225, because it expected five monsters on one spot. It now expects the first on the point and the others at least 10 units apart.

## Verification

- Full check on `aa1cb6bc`: all that ran passed, 1,919 and 369 tests, 12 play scenarios and the mall test. Not run, because files or packages are missing here: two winter boss tests, the GM slot test and seven portal test files.
- The web training test ran in a second pass with its own database, and `-MonsterSync` again after its correction. Both passed.
- **Pending:** the official client. Nothing was tried live.

## Next

- In a war: sword, bow, repair kit, catapult and barricade, as in #223.
