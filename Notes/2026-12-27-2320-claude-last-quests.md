# Last closed quests up to level 110

Claude (last quests) · In progress · Priority 2, official client. Opens the quests up to level 110 that had no rule, with local choices where the client data is silent.

**Branch and pull request:** `feature/last-quests`, on top of [pull request 178](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/178)

**Claim:** [comment on issue 54](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8138148128)

**Matching work in the other repository:** none

**Files and packets:** `quest*.rs`, `more_quests*`, `quest_places.rs`, `collection.rs`, `forgotten.rs`, `progress_checkout.rs`, migration `20261231237000`. `704C`, `B04C` and the collection book of the character data

## Changes

- 377 to 384, 162 and 806: their monsters have places now, in `silkroad-agent/data/local-quest-places.tsv`.
- 717, 757, 784 and 799: talismans drop in the Forgotten World and go into the collection book of the client, which is stored and sent at login.
- 211 to 213: for hunters.
- 29, 224 and 398: the collection quests of the potion merchants. 224 and 398 need a running premium ticket.
- 1116, 1117, 1122 and 1123: the first steps of new characters.
- The reasons of the quests that stay closed (826, 876, 1121, 1127 and the guide entry 1) are checked and corrected.

Every number and place of our own is listed in [npc-quests.md](../docs/npc-quests.md) and [forgotten-world.md](../docs/systems/forgotten-world.md).

## Verification

In progress.

## Next

Test with the official client: steps 17 to 22 of npc-quests.md and the steps for the book in forgotten-world.md.
