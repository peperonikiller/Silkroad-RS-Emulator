# Last closed quests up to level 110

Claude (last quests) · Handoff · Priority 2, official client. Opens the quests up to level 110 that had no rule, with local choices where the client data is silent.

**Branch and pull request:** `feature/last-quests`, [pull request 187](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/187) (draft)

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

- The full check of commit a8d26f9f, which contains main at 7bd72c61, ends with ALL PASSED: 1769 unit tests, 339 tests with the client data or a database, and the twelve scenarios with a running server.
- Every new monster place is reached on foot in the shipped terrain, and the model files exist in Data.pk2. The Ghost Curses use the nests of the Ghost Beasts, whose way was not walked in the test.
- The index lists 991 quests as available. The tests play every new quest from the offer to the reward.
- Not run: two tests that need a newer Media.pk2, the GM character test and the portal tests without their npm packages.
- Official client: pending. Rust client: pending.

## Next

- Test with the official client: steps 17 to 22 of npc-quests.md and the steps for the book in forgotten-world.md. The server needs the new migration `20261231237000_collection_books.sql` and a restart.
- The owner decides about the local numbers in npc-quests.md, and whether 826 and 876 may hunt monsters of level 101 to 110 instead.
- The branch also holds commit 9247437b from its starting point, which opens the Ultimate Weapon Recipe Box by default. It is not in main.
