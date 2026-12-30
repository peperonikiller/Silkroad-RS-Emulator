# Blues and white stats on drops

Claude (RobinNoop) · Done · Owner-assigned. Monster equipment rolls blue options and white stats by default.

**Branch and pull request:** `feature/drop-stats-default`, [PR 244](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/244). [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8208841522).

**Matching work in the other repository:** none.

**Files and packets:** `silkroad-agent/src/config.rs`, `silkroad-agent/src/game/loot.rs` (tests), `config-templates/agent_server.toml`, `docs/loot-tables.md`. No packets.

**Changes:**

- `local-drop-stats` is now `true` by default. The rolls themselves are unchanged: each white stat evenly from 0 to 31, and 75/20/5% for zero, one or two blues.
- A `[game.loot]` section that leaves a key out now gets the default of that key. Before, a missing `local-drop-stats` always meant off.
- A server that sets `local-drop-stats = false` keeps the rolls off.
- Items that already exist do not change. Named boss equipment gets the rolls too.

**Verification:** on server main `099cd501`, the regular suite passed 1,955 tests and the packed-data suite 376, none failed. They cover the default, a partial `[game.loot]` section, the off switch, and that rolled stats survive pickup and saving. Three packed-data tests need a newer `Media.pk2` or a GM character and did not run. The recovery scenarios were not run. No official-client test.

**Next:** build and restart the game agent. No migration, no client change. In the official client, pick up monster equipment and compare the white stats and blues in the tooltip before and after a reconnect.
