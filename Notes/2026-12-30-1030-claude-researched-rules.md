# Open rules settled by research

Claude (RobinNoop) · In progress · Owner-assigned. Priority 12.

**Branch and pull request:** `feature/researched-rules`
Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8224770059

**Matching work in the other repository:** none

**Files and packets:** `game/drop.rs`, `game/announcements.rs`, `game/arena/`, `game/instance/`, `config.rs`, `tools/npc_shops.py`, `data/npc-shops-1696.tsv`, `config-templates/`, docs. No new packets, no migration.

## Changes

- All loot becomes free for everybody after 30 seconds, not only the two temple coins. Quest items stay with their owner. Rare finds are still announced when somebody else picks them up later.
- Battle arena: EXP and skill EXP for every finished match, and arena coins with each of the five rewards of the day.
- Survival arena: party and solo coins with each of these rewards. "Buy title" at the manager takes them. Parties play the best of five rounds instead of three.
- Battlefield of Infinity: all eight fights are open, with 20 stages, and a victory gives everybody inside one arena coin.
- An older page read the arena numbers of the world data as coins. They are kills of an ordinary monster.

## Still without an answer

Searched in the client files, its built-in guide, the web and the official site (its guide pages are closed): gold for a gemstone, strength of the mercenary abilities, penalties for murderers, EXP and gold for a won battlefield, contents of its treasure box, prizes of a survival season.

## Verification

Pending.
