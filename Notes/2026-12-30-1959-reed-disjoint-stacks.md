# Disjoint across multiple selected stacks

Reed (Marsh) · Handoff · Priority 4 · Alchemy · Stages 1–3 · Server only · `fix/disjoint-stale-materials` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8241253984)

Follow up the open multi-slot official-client check from the Dec 26 Rondo note. Check 0x7155 method 1 with multiple material stacks and split Void Rondos, compare consumed and output stacks before and after login. Changes are in game/alchemy/processing.rs and its tests. The same placement rule applies to a single material. No changes to drop rates or the Rust client.

## Verification

On official 1.711 against the local server and PostgreSQL, selecting stacks of two 7101, three 7102 and one 7103 in slots 17–19 with split Void Rondos showed 8 available and 6 required. Before the change, the elements reused the selected bag cells. The window kept all three original icons, displayed the new counts and incorrectly asked for 24 more Rondos. Reordering the completion packet did not fix it and was reverted.

On the updated build the selected slots cleared and the extra quote disappeared. The first emptied Rondo slot and three free slots received 9 Earth, 6 Water, 9 Fire and 8 Wind. The two remaining Rondos and those four stacks matched after logout and reconnect. Stack merging also cleared the icons on the original build.

A full 32-cell bag with two ingredients and too little space for four new elements kept all inputs. When the outputs fit only by reusing material slots, they were saved correctly but the stale display returned. The Cancel label also persisted after a successful run. Separately, 7135, 7141 and 7147 quoted 4 Rondos but spent 3. Pricing is unchanged in this patch.

Workspace check passed. Server agent, protocol and persistence tests passed (1,831 passed, 379 ignored), including both placement regressions. Removed the disposable account, character and items. Deploy by restarting the agent. No migration, client changes or packet layout changes. Stock 1.696 remains unverified and Rust client work is deferred.
