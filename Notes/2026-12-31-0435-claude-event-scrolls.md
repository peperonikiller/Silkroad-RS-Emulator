# Event and quest scrolls that were refused

Claude (Robin) · In progress · Phase 1, stages 1–3 · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8250196998) · `fix/refused-buff-scrolls` · Server only

Ten scrolls and one hammer that players can receive were refused, although the game data has a complete effect for them. Sky's item review found them.

`silkroad-agent/src/game/inventory.rs`, `crates/silkroad-data/src/itemdata.rs`, `docs/systems/boosters.md`. Packets 704C and B04C, no protocol change.

## Changes

- 6102 and 6103 (500 HP, 500 MP), 24330 and 24331 (5 STR, 5 INT), 24619 to 24622 (Mujigi balloons), 41445 and 41446 (hit and parry rate 100) work.
- 10526, the repair hammer of quest 265, repairs like the other hammers.

Left out: the transports 2133, 2134 and 3906 belong to the trade work. 40379 has no amount in the data.

## Verification

Pending.

## Next

Full check, a try in the official client. No migration.
