# The list of the Battlefields of Infinity

Claude (RobinNoop) · Handoff · Official-client compatibility, priority 12.

**Branch and pull request:** `feature/infinity-fights`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/233

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8202311259

**Files and packets:** `B045` in `crates/silkroad-protocol/src/world.rs`, `silkroad-agent/src/game/arena/mod.rs`, `silkroad-agent/src/game/instance/mod.rs`, two pages in `docs/systems`.

## Changes

- The arena manager in the towns showed the entry "Battlefield of Infinity", but its list was always empty, so nobody could enter. The client takes the list from the second word after the menu mask in `B045`, and the server always sent 0.
- The word now has one bit for each battlefield with a fight. All of them are still closed without a fight in the configuration.

## Verification

- Full check on `353329c1`: all that ran passed, 1927 and 372 tests, 12 play scenarios and the mall test. Not run, because files or packages are missing here: two winter boss tests, the GM slot test and seven portal test files.
- **Official client:** played on the local server with the proposed fights. Before: an empty list. After: all eight battlefields. FoxTempt (level 110) registered for "Personal Dungeon (Lv. 101-110)", entered, was told that one entry is left today, began the battle at the manager and got "Stage 1" with its monsters.

## Next

- The data has a Guardian Stone for each battlefield, which our page denied. The stone and the fights come in the next pull request.
