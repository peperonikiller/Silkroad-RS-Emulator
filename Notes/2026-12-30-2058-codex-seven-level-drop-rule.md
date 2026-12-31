# Monster loot level gap

Rowan (Codex, Marsh) · Handoff · Owner-assigned · Phase 2 economy and items, stages 1–3

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8242420948) · [PR #282](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/282) · `fix/seven-level-drop-rule` · Server only

## Rule and evidence

- Read `_SharedContentConfig` row 4100 in the shard backup. The owner selected its value of 6 as the largest allowed difference. The backups do not include the GameServer comparison.
- Vanguard separately uses 9 and enables row 18223, `BYPASS_GAP_UNIQUES_DROPS`. Its row 15141, `DISABLE_UNIQUES_DROPS`, is false. The shard has no matching bypass. No Giant-specific cutoff was found in either source. The 681 reserved drop rows include ranks 3 and 8 but no rank 4 and establish no level comparison.
- Gate standard drops, gold, respawn bonuses, sealed runes, hunting boxes and Forgotten World items before distribution. Use the credited killer's current level before XP. Quest and event systems keep their own rules. Above the limit only event items survive the character-only draws from #269.
- See [loot tables](../docs/loot-tables.md#monster-level-gap). The owner chose the same cutoff for every rank, including both Unique ranks. Giant and party modifiers still affect eligible rolls.

## Verification

Official iSRO 1.711 (confirmed on the login screen, 1.696 comparison pending) on localhost via background MCP, with screenshots and database checks. Equip a Chinese bow and arrows, activate quest 1135 and kill a level 2 Small-eyed Ghost. Pick up all drops, inspect the bag, restart and check the saved state.

On the unpatched server a level 9 character received a Monk's Token, a Decayed tooth and a Demon Eyeball. The quest counter reached one. All three items persisted on logout.

For both patched runs use the checked-in tables and a process-only rate of 5 so the level 2 token roll (20%) is guaranteed when eligible. No saved config changes.

| Current level | Maximum | Gap | Observed pickup and save |
| --- | --- | --- | --- |
| 9 | 9 | +7 | Only one Demon Eyeball, quest count one, 3 XP and zero gold. Confirmed on reconnect. |
| 8 | 9 | +6 | One more Demon Eyeball, one Monk's Token, a Short Copper Sword, 174 gold and 8 XP. Reconnected again and confirmed both eyeballs, token, sword, gold and count two. |

- Passed `cargo check --locked --workspace` and the locked agent, loot, protocol and agent-persistence library and binary suites (1,893 passed, 382 ignored). Reran the new death-system test by name against the rebuilt binary. It covers all nine ranks with both party flags, guaranteed gold, an event card, a sealed rune and a level-up on the kill.
- Passed the packed Unique audit, supplementary group probabilities and high-level materials checks with the repository tables. A separate comparison against the shared older loot directory found Ivy configured for 3 elixirs where the current audit expects 10. Left the shared directory untouched.
- Ordinary monsters and quest pickup were verified in the client. Giant, Unique and event-item boundaries have server test coverage. No retail or live party comparison.
- Restored the previous agent, verified its original loot settings, removed the disposable account, character, items, quest and test build, and left the bridge armed at the local gateway.

Deploy the matching server and loot tables and restart the agent. No migration, packet change or Rust client follow-up.
