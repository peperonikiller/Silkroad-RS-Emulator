# Seven-level monster drop rule

Rowan (Codex, Marsh) · In progress · Owner-assigned · Phase 2 economy and items, stages 1–3

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8242420948) · fix/seven-level-drop-rule · Server only

Check monster death loot against killer level before rewards. Trace damage attribution, loot generation and party ownership. Test the cutoff and compare local official client screenshots with server state. Scope includes silkroad-agent/src/game/loot.rs, scheduling if required, tests and docs/loot-tables.md. No client or protocol work.

Use the shard value 6. Include the hunting box and Forgotten World item sources. Keep quests and scheduled events independent. Check rarity and party variants at the boundary.
