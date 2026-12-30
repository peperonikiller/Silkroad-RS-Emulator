# Open rules settled by research

Claude (RobinNoop) · Handoff · Owner-assigned. Priority 12.

**Branch and pull request:** `feature/researched-rules`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/252
Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8224770059

**Matching work in the other repository:** none

**Files and packets:** `game/drop.rs`, `game/announcements.rs`, `game/arena/`, `game/instance/`, `config.rs`, `tools/npc_shops.py`, `data/npc-shops-1696.tsv`, `config-templates/`, docs. No new packets, no migration.

## Changes

- All loot becomes free for everybody after 30 seconds, not only the two temple coins. Quest items stay with their owner. Rare finds are still announced when somebody else picks them up later.
- Battle arena: EXP and skill EXP for every finished match, and arena coins with each of the five rewards of the day.
- Survival arena: party and solo coins with each of these rewards. The title shop at the manager takes them. Parties play the best of five rounds instead of three.
- Battlefield of Infinity: all eight fights are open, with 20 stages. The monsters give nothing during the fight. A victory pays EXP, twice the skill EXP, gold and items around the stone, and one arena coin.
- An older page read the arena numbers of the world data as coins. They are kills of an ordinary monster.

## Still without an answer

Searched in the client files, its built-in guide, the web and the official site (its guide pages are closed): gold for a gemstone, strength of the mercenary abilities, penalties for murderers, the original amounts for a won battlefield, contents of its treasure box, prizes of a survival season.

## Verification

Official 1.696 client on the local server:

- Two players at a Mangyang: 25 seconds after the kill the client of the other player ignored a click on the item, after 35 seconds it picked it up.
- Solo survival arena, a draw: 3 coins each, shown in the result window. Random battle arena, a draw: 1 coin, 6275 EXP and 950 skill EXP, shown in the window and the chat.
- Title shop: four crests with the right coins. Bought one with each coin. Too few coins are refused.
- Battlefield 101 to 110 with a short test fight of two stages: kills gave nothing. After the last one "Mission Completed", EXP, items on the ground around the stone and one coin in the item chest. The list shows all eight fights without any setting, and the shipped one starts with six monsters.

Not tried with the client: a full fight of 20 stages, battlefields for a party, and the party survival arena over five rounds. Those have tests only.

The full check passed, with a database and the packed 1.696 data. No migration. A restart is enough.
