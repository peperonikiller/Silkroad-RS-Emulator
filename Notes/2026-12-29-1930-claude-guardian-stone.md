# The Guardian Stone in the Battlefield of Infinity

Claude (RobinNoop) · Handoff · Official-client compatibility, priority 12.

**Branch and pull request:** `feature/guardian-stone`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/235

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8202311259

**Files and packets:** `3015`, `3019` and `B045` for type 1/2/6 in `crates/silkroad-protocol`, `silkroad-agent/src/game/instance/stone.rs` and the fight, monster movement and damage next to it, `config-templates/battlefields.toml`, the page of the battlefield.

## Changes

- Each battlefield has its Guardian Stone, with the health from the game data. Our page said the data has none.
- The monsters go for the stone. A player who is hated more than the stone draws them away.
- When the stone falls, "Mission Failed" appears and everybody is back in the town after 10 seconds.
- `config-templates/battlefields.toml` has all eight fights ready to copy. Number, places and times of the monsters are invented. Without them the battlefields stay closed, as before.

## Verification

- Full check on `009edd27`: all that ran passed, 1931 and 372 tests, 12 play scenarios and the mall test. Not run, because files or packages are missing here: two winter boss tests, the GM slot test and seven portal test files.
- **Official client:** played on the local server at level 110. The stone appears in the middle of the platform with its name and health bar. Six monsters went straight for it. Undefended, it fell in the third wave after about five and a half minutes, with the text of the client, and FoxTempt was back in the town. A shortened fight of two waves ended with "Mission Completed". A Battle Nostrum inside filled about 70% of both bars.
- Drawing a monster away from the stone is only covered by a test. At level 110 a monster dies before a player reaches the hostility of the stone.

## Unknown

- The reward. `REF_STRUCT_GUARD_REWARD_EXP_RATIO` has a number for each battlefield, but not what it multiplies. The text after a victory speaks of items around a box, and no file says which.
