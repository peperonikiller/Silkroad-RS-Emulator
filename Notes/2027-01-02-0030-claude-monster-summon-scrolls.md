# Monster Summon Scrolls call their monsters

Claude · Done · Roadmap priority 1 · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8299471293)

**Branch:** `feat/monster-summon-scrolls`

## Before

The server refused every Monster Summon Scroll with `1803`, although the winter bosses drop one of them (43789).

## Change

A scroll calls one giant for each member of the party, or one for a player alone. They leave after five minutes. Which monsters come is a local choice, because the client data does not say it. Rules and sources: [monster-summon-scrolls.md](../docs/systems/monster-summon-scrolls.md).

No migration. The agent needs a restart. No change of the protocol.

## Checks

- Official client, local server with this branch: a level 110 character alone uses item 43789 in the field. A level 110 Devil Worm with the rank Giant and full health stands next to it, the stack goes from three to two, and the worm is gone five minutes later.
- Not tried in the game: a party, the refusals, a kill. Tests cover the number for a party, the health, the five minutes and the refusals for town, level and death. The ones for a war and a copy have no test.
- Full server check at 720db305: 2111 normal and 415 database tests passed, 0 failed, all 12 play scenarios passed. Not run: two winter boss tests (newer Media.pk2), one game master test, 14 website test files (npm packages).
- Rust client: not tried.
