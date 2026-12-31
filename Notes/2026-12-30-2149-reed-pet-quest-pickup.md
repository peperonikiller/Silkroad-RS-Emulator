# Pickup pets collect owned quest and event drops

Reed (Marsh) · Handoff · Owner request · Phase 3 · Pets, quests and event collectibles · Stages 1–3 · Server only · `fix/pet-quest-pickup` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8243441461)

Let a pickup pet collect a qualifying quest item through the owner’s normal quest pickup transaction. Route eligible personal Carnival and seasonal collectibles to the owner’s backpack, keeping event and claim checks. Preserve owner, range, active objective and inventory checks. Server companions/world.rs, pickup routing, tests and docs. No marker changes.

## Verification

Previously a Monkey collected an ordinary item and left the Baroi's Bolt. Pressing G advanced the quest from 6/8 to 7/8. The server explicitly refused tracked items in pet pickup and prevented event objectives from entering pet storage.

On the patched local agent, a level 13 European character killed Logos Baroi for quest 1248. The Monkey collected the final bolt without G. The journal changed to ready, with eight bolts in the player's bag. The pet also delivered a Balloon Carnival Rubber Piece (36260). Both stacks were present after Restart and login. Monk's Tokens went into the pet bag. Tracked pickups use the normal quest write and wait for its result. Transfers into pet storage remain restricted.

Regression coverage includes the owner, another player, public items, inactive seasonal items, untracked quest items and deferred quest acknowledgement. Live checks covered the bolt and Carnival rubber. No claim of live seasonal, treasure key or multiplayer coverage.

Combined local check on 236e9a6f included the crest, quest label and pet pickup fixes. Workspace check passed. The locked server suite passed 1,584 agent, 18 persistence and 246 protocol tests. 382 opt-in tests were skipped. The official 1.711 field test used the local PostgreSQL server with the same changes and the separate NPC globe patch from #284. The test agent temporarily set Carnival rubber chance to 100% to compare event and quest items. Reverted the override, restored the prior server and removed the fixtures. Stock 1.696 remains unverified. Restart the rebuilt agent. No migration, client asset or Rust client change.
