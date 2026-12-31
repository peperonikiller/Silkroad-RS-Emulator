# Show the owner of a quest drop

Reed (Marsh) · Handoff · Owner request · Phase 3 · Quest drops · Stages 1–3 · Server only · `fix/quest-drop-owner` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8243440893)

Send the owner’s character name on owned quest item spawns and preserve trade names. Scope is server drop creation, visibility and tests. Official field checks will also record visible map guidance. No marker edits. Related turn-in audit [court](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8243316484).

## Verification

The server already serializes the owner-name field for quest items but supplied only a trader name. Save the owner's public name at drop creation and use it for the ground label. This keeps job aliases private to the same extent as the player spawn. Pickup eligibility, expiry and caravan names are unchanged.

With quest 1246 active and the Monkey dismissed, kill an Edenp near Witch's Lighthouse. Holding Z in the official client showed `Shiny Hairpin(ReedQuest)` under the same character’s name. An adjacent Rubber Piece had its normal label. The regression checks that only the owned objective keeps a name after the owner despawns. A second live viewer and a job outfit were not exercised.

Combined local check on 236e9a6f included the crest, quest label and pet pickup fixes. Workspace check passed. The locked server suite passed 1,584 agent, 18 persistence and 246 protocol tests. 382 opt-in tests were skipped. The official 1.711 field test used the local PostgreSQL server with the same changes and the separate NPC globe patch from #284. The test agent temporarily set Carnival rubber chance to 100% to compare event and quest items. Reverted the override, restored the prior server and removed the fixtures. Stock 1.696 remains unverified. Restart the rebuilt agent. No migration, client asset or Rust client change.
