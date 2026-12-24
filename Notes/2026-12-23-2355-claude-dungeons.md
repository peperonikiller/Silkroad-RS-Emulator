# Dungeon copies, party calls and the Battlefield of Infinity

Claude · Handoff · Assigned as part of the [remaining systems](2026-12-23-2215-claude-remaining-systems.md). Copies of a map for one group, calls into them and the battlefield are built and tested in code. The fights are empty until the owner fills them in.

**Branch and pull request:** `rs/dungeons`, part of `feature/remaining-systems`

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/game/instance/`, `comp/pos.rs`, `game/recovery.rs`, the protocol module `dungeon`. Packets 7519, 751A, 751C, 751D, 7588, 300C type 0C1A, and 705A for gates 228 to 235. Codecs only for 766A, B66A and 366A

## Changes

See [dungeon calls](../docs/systems/dungeon-calls.md), [Battlefield of Infinity](../docs/systems/battlefield-of-infinity.md) and [Vicious Shadows](../docs/systems/vicious-shadows.md). `Position` carries the number of the copy. New code that measures a distance between two things must use `distance_to` or `gap_to` of `Position`, never the raw coordinates. Something that appears next to somebody must use `beside`.

## Verification

Codec tests with exact bytes and behaviour tests pass. So do the test with the local Media.pk2 and Data.pk2 and the full schedule tests. The test of the entry table needs a database and did not run. Tests with two copies cover sight, attacks, contests, transports, area damage, damage over time, heals and shared loot. `world::tests::standard_merchant_target_has_shop_bit_without_flag_war_or_tax` in the protocol fails since the merge of the other systems, not because of the dungeons. Neither client was tested.

## Next

Apply migration `20261229000023_dungeon_entries.sql` and restart. Write a fight into `[game.dungeons]`, then follow the scripts in the pages with the official client. The Vicious Shadows need the floor of region 801A and the movement messages of dungeon regions.
