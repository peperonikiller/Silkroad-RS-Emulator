# What the fortress war still lacks

Agent · Handoff · The owner asked for the rest of the fortress war. Towers that attack, production at the smith, flags and siege items, the blessing, and a check of the three fortresses that are switched off.

**Branch and pull request:** `feature/fortress-second-half`, [#188](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/188)

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8139268943

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/game/fortress`, `game/flowers.rs`, `free_pvp.rs`, `inventory.rs`, `statues.rs`, `target.rs`, `visibility.rs`, `schema.rs`, `silkroad-agent/data/fortress-*.tsv`, `crates/silkroad-protocol/src/fortress.rs`, `crates/silkroad-data/src/itemdata.rs`, migration `20261231238000`, `docs/systems/fortress-war.md`. `705E` and `B05E` kinds `03`, `04`, `0D` to `10` and `1C`, `704C` with fortress items, `B045` bit `18`. The Cave of Discipline, the arenas and `game/jobs` are left out.

## What changed

- Towers of lightning, blaze, freezing and dark hurt the attackers around them from the second form on.
- The smith can be employed, takes orders, and hands the goods over once.
- Five flags, ten summoning tablets and the vibration bomb work in the war.
- The manager sells the blessings of the client.
- Gates, structures, guards, pulleys, return points and exits of all four fortresses are checked on the shipped map. The gates of Constantinople got the size of their model. Only the Bandit fortress has a war by default.
- The start-up check also looks for the migrations of the defences and the cave, which nobody had added.

What is missing, with the reasons, and the local choices are in `docs/systems/fortress-war.md`.

## Checks

The full local check passed on `85aaa22c`: 1689 default tests, 331 tests with client data or database, 12 play scenarios and the mall test. Not run: two winter event tests (need a newer Media.pk2), one GM test (needs a prepared character) and 7 portal test files (npm packages missing).

## For the next person

- Apply `20261231238000_fortress_production.sql` and restart the agent. No client change.
- Nothing here was tried in the official client. The steps are at the end of `docs/systems/fortress-war.md`. The riskiest moments are the first flag and the first tablet, because they use two spawn layouts.
- Open for the owner: experience and loot of the summoning scrolls, how long a tablet monster stays (10 minutes now), the reuse of a blessing (1 hour now), siege vehicles.
