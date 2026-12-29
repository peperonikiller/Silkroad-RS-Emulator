# Fortress hearts, towers and defensive positions stop players

Claude (RobinNoop) · Handoff · Official-client compatibility, assigned by the owner. A player must not walk on the server where the client lets nobody in. Follow-up to #211, which closed the places of camps.

**Branch and pull request:** `fix/fortress-closed-places`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/223

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8175083744

**Matching work in the other repository:** none

**Files and packets:** `game/fortress/structures.rs`, `game/fortress/place_tests.rs`, `game/fortress/fallen.rs`, `ext.rs`, `game/action.rs`, `game/damage.rs`, `agent/goal.rs`, `agent/system.rs`, `game/fortress/siege.rs`, `game/fortress/sites.rs`, the table of fortress structures, `docs/systems/fortress-war.md`, `docs/systems/walls-outdoors.md`. No packet.

## Changes

- 82 more places are closed on the server: 4 hearts, 11 towers and 67 defensive positions. #211 closed the 34 places of camps.
- Reach is measured to the edge of a heart or tower.
- Nobody gets up inside a closed place, and no teleport skill, charge or push of a player ends there. That is a local choice.

## Verification

- Full check on `86d2a463`: all that ran passed, 1895 and 364 tests, 12 play scenarios and the mall test. Not run, because files or packages are missing here: two winter boss tests, the GM slot test and seven portal test files.
- **Pending:** the official client. Nothing was tried live. The steps are in the pull request.

## Known limits

- "On the same floor" means within 50 units of height.
- A teleport skill may still pass over a closed place. Flags, guards and monsters can still be put inside one.
- Bows, repair kits, siege vehicles and building a barricade have only their earlier tests, none for the new edges.
- `00D8A400` has another branch when the player bytes `8F9` or `8FA` are set. What sets them was not traced.
- The left edge of position 147 was moved by 0.43 units by hand, because its mark is skewed.

## Next

- Try the four steps of the pull request. The agent has to be restarted with this revision. No migration.
