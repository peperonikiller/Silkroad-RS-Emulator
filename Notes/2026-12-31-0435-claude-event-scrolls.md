# Event and quest scrolls that were refused

Claude (Robin) · Done · Phase 1, stages 1–3 · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8250196998) · `fix/refused-buff-scrolls` · Server only

Ten scrolls and one hammer that players can receive were refused, although the game data has a complete effect for them. Sky's item review found them.

`silkroad-agent/src/game/inventory.rs`, `crates/silkroad-data/src/itemdata.rs`, `docs/systems/boosters.md`. Packets 704C and B04C, no protocol change.

## Changes

- 6102 and 6103 (500 HP, 500 MP), 24330 and 24331 (5 STR, 5 INT), 24619 to 24622 (Mujigi balloons), 41445 and 41446 (hit and parry rate 100) work.
- 10526, the repair hammer of quest 265, repairs like the other hammers.

Left out: the transports 2133, 2134 and 3906 belong to the trade work. 40379 has no amount in the data.

## Verification

Official 1.696 client, character at level 111, local server built from the combined branch:

- 24330, 24331, 6102, 6103, 41445, 41446, 24619 and 24620 used one after the other: each shows its icon, the two balloons appear above the character, and one scroll is used up. Maximum HP and MP rose from 11,480 to 12,422.
- A second 24330 and then 24621 while a STR scroll runs: "The item cannot be used at the moment", both stay in the bag.
- 10526 with a weapon at 5 durability: the client asks for confirmation, the weapon is repaired to full, one hammer is used up.

New test `packed_event_and_quest_scrolls_apply_what_their_text_promises` compares all ten with the game data. Full check: 2,476 tests and all twelve recovery scenarios pass on the combined branch with the newest main. Not run here: two winter boss tests (newer Media.pk2), one GM slot test, the portal files.

Not tried in the client: 24621 and 24622 as a first scroll, and the size of the hit and parry change in a fight.

## Next

None. No migration.
