# Numbers for damage without a swing

Claude (RobinNoop) · Handoff · Official-client compatibility, priority 5, assigned by the owner. Traps, areas, the hawk, returned damage and fortress towers show how much they took.

**Branch and pull request:** `feature/damage-without-attacker`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/222

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8175714143

**Matching work in the other repository:** none yet. The Rust client does not show `B0BC`.

**Files and packets:** `B0BC` in `crates/silkroad-protocol/src/combat.rs`, `event/mod.rs`, `sync/mod.rs`, `game/damage.rs`, `game/hostility.rs`, tests, `docs/skill-parity.md`, `docs/official-message-review.md`

## Changes

- Such damage only lowered the health bar. The client has a message for the number alone (`00DCE390`), which was half read before.
- Kind 4 for the Bloody Trap, which adds its explosion. Kind 1 for the rest. The number is what the target really lost after shields.
- The remaining half-read messages in the review now have their full layout. `354E` (shield of a caravan) and `3514` (window with quest rewards) could be used later.
- **Inferred:** that the original used kind 1 for all of these. Burning, poison and bleeding stay without a number.

## Verification

- Full check on `22246fd3`: all that ran passed, 1894 and 362 tests, 12 play scenarios and the mall test. Not run, because files or packages are missing here: two winter boss tests, the GM slot test and seven portal test files.
- **Pending:** the official client. Nothing was tried live.

## Next

- In the client: let a Bloody Trap go off, step into a fire trap, and hit somebody who returns damage. Watch from a second window.
- The agent has to be restarted with this revision. No migration.
