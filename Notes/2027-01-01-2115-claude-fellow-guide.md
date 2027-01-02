# Fellow pets after the guide

Claude (Robin) · In progress · Owner assignment, official-client compatibility · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8296507798) · `feat/fellow-guide` · Server only

The owner gave a guide of the original game as the reference for fellow pets. [The comparison](../docs/systems/fellow-pets.md#guide-of-the-original-game) lists every rule.

## Changes

- Satiety falls with time by default. From 70 percent the pet fights like one ten levels higher, up to 30 percent like one ten levels lower. Before, it lost half of its values below 30 percent.
- Evolution and level transfer work by default.
- A death by a monster from level 10 costs experience, never a level.
- A PvP cape sends attack and fellow pets away and blocks their scrolls (`18B9`).
- Monsters up to level 140 drop Enhanced Water of Life.

`fellow-local-rates` now only switches the wear of pet gear. No migration, no protocol change.
