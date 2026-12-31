# Collection quest globe after the final pickup

Reed (Marsh) · Handoff · Owner follow-up · Phase 3, priority 6 · Quest turn-in guidance · Stages 1–3 · Server only · `fix/ready-collection-globe` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8244279444)

Check the quest-list globe on collection 1248 immediately after its eighth bolt and after reconnect. Ready quest 1251 works on login with #284. Investigate why the collection still showed its hunting area. Scope is game/quest.rs, 30D5 and 3013 objectives, tests and docs. No pickup, ownership, quest reward or NPC position changes.

## Verification

The official client uses both the quest's receiver list and the individual objective flags. With #284 on d31459bc, quest 1248 still displayed “On” at eight bolts. The globe highlighted the Forest of Sorrow immediately after pickup and again after reconnecting in Constantinople.

Set the objective flag to 0 once a quest is ready. Hunting keeps 1. The progress builder preserves each objective's text, count and the existing receiver IDs for 0x30D5 and 0x3013. This only changes what the client displays. No changes to drops, turn-in eligibility, rewards, character storage or the client.

Local official 1.711 check with keyboard, mouse, screenshots and PostgreSQL on December 30. Open Q and click the globe with seven Baroi's Bolts. The forest is highlighted. Kill Logos Baroi and use G for the eighth bolt. Both the inventory and the ready journal row contain eight. The objective changes to “Done” and the yellow exclamation mark identifies Outpost Guard Dave at Eastern Europe Outpost 1. The separate Deliver Wolf Claws objective (1251) also shows “Done” and its globe identifies Adventurer Demetri in Constantinople. Both objectives, counts and NPC tooltips were checked again after reconnecting in town.

Regression test covers 7 → 8 on the live progress builder and equality with the login snapshot. Locked offline agent, persistence and protocol tests passed (1,860 passed, 382 ignored, zero failures), including the new case. Locked offline workspace check and git diff --check passed.

The temporary test account, character, items and builds were removed. The previous local server was restored. Restart the agent to deploy. No migration or client changes are needed. The official pack used for gameplay was 1.711. Stock 1.696, live iSRO and other quest chains were not playtested in this pass. Rust client work remains deferred.
