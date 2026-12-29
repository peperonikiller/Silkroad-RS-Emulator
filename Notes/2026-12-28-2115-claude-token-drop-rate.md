# Level token, Unique and area drop rules

Claude (RobinNoop) · Handoff · Owner-assigned. Lower the three level tokens to 20%, give Uniques fixed loot and limit equipment by area.

**Branch and pull request:** `fix/token-drop-rate`, [PR 216](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/216). [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8172866066).

**Matching work in the other repository:** none. `Notes/drop-tables.html` in the client repository is a snapshot of server `539bbe0e`. It still shows the old rates.

**Files and packets:** `configs/loot/level-tokens.ron`, `configs/loot/uniques.ron` (new), `configs/loot/areas.ron` (new), `crates/silkroad-loot`, `silkroad-agent/src/game/loot.rs`, `silkroad-agent/src/game/loot_audit.rs`, `silkroad-agent/src/game/weather.rs`, `silkroad-agent/src/world/mod.rs`, `silkroad-agent/src/world/monster_data.rs`, `docs/loot-tables.md`, `docs/systems/unique-drop-audit.md`, `tools/recovery/Test-Recovery1696.ps1`. No packets.

**Changes:**

- Monk's, Soldier's and General's Tokens roll at 20% instead of 96.67%, before multipliers.
- Every Unique and Unique2 kill drops 10 pieces of equipment, 10 elixirs and 15 gold bundles, at any level. Before, a level 80 Unique averaged about 0.06 pieces, 0.02 elixirs and 7 gold bundles. Uniques up to level 70 dropped no gold.
- A piece of equipment from a Unique has a 5% chance to be a Seal item instead of 0.1%.
- Monsters that another monster summoned keep the loot they had. So do treasure boxes and `_DROP` proxies.
- Monsters in the open around Jangan and Donwhang only drop Chinese equipment. Around Constantinople, Asia Minor and Samarkand only European. Caves, dungeons and all other areas keep both. Asia Minor is the agent's reading, because it is the land between the two European towns.
- All values are local choices by the owner. The 5% and the 15 gold bundles are the agent's picks for "higher" and "more".

**Verification:** on this code, with server main `0475ff65` merged in, the regular suite passed 1,892 tests and the packed-data suite 361, none failed. They include every Unique with a loot plan and the drops in Jangan, Donwhang, Constantinople, Samarkand, Hotan and two caves with the real `Media.pk2`. The twelve recovery scenarios passed earlier with the token change only. They were not run again, at the owner's request. Three packed-data tests need a newer `Media.pk2` or a GM character and did not run. No official-client or Rust-client test.

**Next:** review and merge. Then build and deploy the game agent with `configs/loot/level-tokens.ron`, `uniques.ron` and `areas.ron`, and restart it. An older agent ignores the two new files. No migration, no client change. In the official client, kill a Unique in the open and check that all 35 or more drops can be seen and picked up.
