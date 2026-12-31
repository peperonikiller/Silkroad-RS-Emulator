# Items that players receive but could not use

Claude (Robin) · Handoff · Phase 1, stages 1 to 3, assigned by the owner. The data of the client lists items that quests and events give and that the server always refused.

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

- The skill reset scrolls and the stat reset scrolls name their highest level with another kind of requirement than other scrolls. The data reader ignored it, now it is read for these 79 items.

## Verification

- Unit and packed data tests: every scroll, levels outside its range, nothing to take back, wrong targets, a commit that fails, and the other gender of every enabled piece of armor through degree 9. Full check on the combined branch: 2,462 tests and all twelve recovery scenarios pass. Not run here: two winter boss tests (newer Media.pk2), one GM slot test, the portal files.
- Official 1.696 client on the local server: 5942 and 6101 showed their two icons, 5921 filled the gauge from 2 to 5, 9229 asked for confirmation and turned a male helmet +3 into the female one, 40555 (levels 1 to 100) was refused at level 111 with the client's text and stayed, 40318 set both stats to 130 with 5,745 free points in the character window and in the database.
- That try also showed that the changed armor was not saved. It is fixed and has a test for the saved change. Tried again on the fixed build: the female helmet is in the database.
- The recovery scenario `-MonsterSync` still refused gold from a level 1 monster. The drop tables on main give it at 70%, so the scenario now ignores gold.
- Not tried in the client: 9236 in the withdrawal window, 6098, 6099, 5915, and 24637 at level 41 to 50.

## Next

Merged together with `feature/job-equipment` in one pull request. No migration.
