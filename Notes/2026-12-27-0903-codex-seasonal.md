# Seasonal Event Manager

Codex · Handoff · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8123311164) · server feature/seasonal-manager on 85aeafb3.

Owner assignment for agent events, So-Ok NPC, encounter spawns, loot, EXP, inventory checkout, SMC schedule and public Events. No new packets. The server accepts existing official-client messages. See [seasonal notes](../docs/systems/seasonal-events.md). Keep the official assets outside Git.

The isolated official launcher applied the 1.705 delta, matching the six event tables and preserving 664 earlier entries. An initial world simulation caught a missing third Knight. Relocated it to walkable ground and verified all four bosses and the NPC. Agent default tests passed (1,158) plus eight isolated event tests and three schedule checks. Website tests passed (39, nine unrelated database cases skipped). The admin route requires authentication.

Added a 10,000-per-character shard goal and a server cleaning credit per boss winner at owner request. Magic Lamp Cleaner is named in a promotion only. No equivalent inventory item found. Goal multiplier and winner rule are local choices, as are drop rates and spawn positions. Live gameplay checks remain for the owner. No Rust client changes yet.

Installed 1.705 with the owner’s approval. No players were connected. Both gateways report 705 current. The agent is healthy, the new Events report is visible and the three schedules are off. The isolated party test verified both EXP gains including a non-contributor. Pending owner walkthrough before enabling.

[PR #161](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/161) combines these changes on 85aeafb3. Verified the installed agent and portal against the tested files. The pre-merge run passed 1,163 default agent cases, 54 targeted cases with isolated PostgreSQL and client data, three world simulations and 42 portal tests. Nine portal database cases skipped. No additional migration or pack update required for this merge.
