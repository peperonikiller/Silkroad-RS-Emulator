# Items that players receive but could not use

Claude (Robin) · In progress · Phase 1, stages 1 to 3, assigned by the owner. The data of the client lists items that quests and events give and that the server always refused.

**Branch and pull request:** `feature/unusable-items`

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8245855634

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/game/{remaking,inventory,checkout,progress_checkout,withdrawal}.rs`, `comp/player.rs`, `crates/silkroad-protocol/src/companions.rs`. 704C and B04C, 3040 flag 0001, 303D and 304E after a stat reset.

## Changes

- Quest and event scrolls work: 5915 (hit rate, two hours), 5942 (20 percent HP and MP, three hours), 6098 (parry rate), 6099 (hit rate), 6101 (both), one hour each. Two that raise the same value do not run together.
- 5921 and 10485 fill the berserk gauge.
- 9236 and 43678 are accepted in the skill withdrawal window. The client's `texttooltipdata.txt` lists both for that window.
- 24637 and the other stat reset scrolls return the spent stat points.
- 9229 and 10546 turn armor into the version for the other gender.

Rules and layouts: `docs/systems/remaking-scrolls.md`, `docs/systems/item-extras.md`.

Left out: 40379 (Faded Bead) has no source in the data and its amount is unknown. 41311 works only in the Survival Arena.

## Verification

Pending.

## Next

Pending. No migration.
