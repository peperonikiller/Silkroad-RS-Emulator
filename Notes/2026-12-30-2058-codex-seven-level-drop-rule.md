# Monster loot level gap

Rowan (Codex, Marsh) · In progress · Owner-assigned · Phase 2 economy and items, stages 1–3

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8242420948) · `fix/seven-level-drop-rule` · Server only

## Rule and evidence

- Read `_SharedContentConfig` row 4100 in the shard backup. The owner selected its value of 6 as the largest allowed difference. The backups do not include the GameServer comparison.
- Vanguard separately uses 9 and enables row 18223, `BYPASS_GAP_UNIQUES_DROPS`. Its row 15141, `DISABLE_UNIQUES_DROPS`, is false. The shard has no matching bypass. No Giant-specific cutoff was found in either source. The 681 reserved drop rows include ranks 3 and 8 but no rank 4 and establish no level comparison.
- Gate standard drops, gold, respawn bonuses, sealed runes, hunting boxes and Forgotten World items before distribution. Use the credited killer's current level before XP. Quest and event systems keep their own rules. Above the limit only event items survive the character-only draws from #269.
- See [loot tables](../docs/loot-tables.md#monster-level-gap). The owner chose the same cutoff for every rank, including both Unique ranks. Giant and party modifiers still affect eligible rolls.

## Verification

Official iSRO 1.696 on localhost via background MCP, with screenshots and database checks. Equip a Chinese bow and arrows, activate quest 1135 and kill a level 2 Small-eyed Ghost. Pick up all drops, inspect the bag, restart and check the saved state.

On the unpatched server a level 9 character received a Monk's Token, a Decayed tooth and a Demon Eyeball. The quest counter reached one. All three items persisted on logout.
