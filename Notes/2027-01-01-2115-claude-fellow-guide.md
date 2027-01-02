# Fellow pets after the guide

Claude (Robin) · Done · Owner assignment, official-client compatibility · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8296507798) · `feat/fellow-guide` · Server only

The owner gave a guide of the original game as the reference for fellow pets. [The comparison](../docs/systems/fellow-pets.md#guide-of-the-original-game) lists every rule.

## Changes

- Satiety falls with time by default. From 70 percent the pet fights like one ten levels higher, up to 30 percent like one ten levels lower. Before, it lost half of its values below 30 percent.
- Evolution and level transfer work by default.
- A death by a monster from level 10 costs experience, never a level.
- A PvP cape sends attack and fellow pets away and blocks their scrolls (`18B9`).
- Monsters up to level 140 drop Enhanced Water of Life.

`fellow-local-rates` now only switches the wear of pet gear. No migration, no protocol change.

## Checks

- Official 1.696 client on the local server, 2027-01-01: with a Red Dragon out, the red cape sent it away when the countdown ended. Its scroll was then refused with `18B9`.
- Full local check: 2,107 normal and 412 ignored tests, both mall checks and all twelve scenarios passed.
- Covered by tests only: the ten levels up and down, the experience lost by a death, the drop of Enhanced Water of Life.
- Not run here: two winter boss tests, one GM slot test and 14 portal test files, because files or packages are missing on this PC.

Local choices: the pace of hunger (300 in 5 minutes), the loss by a death (2 percent of the level) and the drop chance. The guide gives no numbers for them.
