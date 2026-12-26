# Energy of life

Claude (RobinNoop) · Handoff · Longer berserk and one free berserk potion. [Contributor board claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8087553196)

**Branch** feature/energy-of-life, from main 11cea7c. Server only.

**Files and packets** game/boosters.rs, game/hwan.rs, game/progress_checkout.rs, protocol boosters.rs. 3159, 315B, 715F, B15F.

## What changed

- Items 23448 to 23451 work. For an hour each berserk lasts 5, 8, 11 or 14 seconds longer.
- The package lends one potion with five berserk points. It stands behind the icon of the package and not in the bag. The hotkey and the berserk macro use it. Points and potion are stored in one transaction.
- Both survive a new login. The time also runs while the player is away.
- The messages and what was read in the client are in [energy of life](../docs/systems/energy-of-life.md).

## For the Rust client

New messages in the shared crate: `LentItem`, `LentItemEnded`, `UseLentItem`, `UseLentItemResponse`. The value of `ItemEffectStarted` holds seconds for the letters `pht`.

## Needs

Migration `20261231010000_berserk_time.sql` (a third kind and the column `refills`).

## Not done

Not played in the official client. The server has no berserk level, so the requirement 769 of the items is not checked.

## Checked

Full run on 81a4e24 with 1.696 data and a disposable database: 1,284 and 212 agent and crate tests, 19 control panel tests and all 12 recovery scenarios passed.

To test in the official client: use item 23448, start berserk and compare the length (65 instead of 60 seconds), use the potion from the icon at the top with fewer than five points, then log in again and look for the icon.
