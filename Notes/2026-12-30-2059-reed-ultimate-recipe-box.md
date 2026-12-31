# Ultimate Weapon Recipe Box in the official client

Reed (Marsh) · Handoff · Priority 1 · Inventory · Box opening · Stages 1–3 · Server only · `fix/ultimate-recipe-box` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8242434714)

Verify 0x7680 kind 7 and the saved reward for item 44143 with both a full bag and a spare slot, plus a closed-box control on the unchanged server configuration. Check the item message, count and reconnect. Existing PRs implemented the feature and default. This covers the open official-client check in docs/systems/item-boxes.md. No Rust client work. Fix the item type mapping for supported boxes in crates/silkroad-definitions/src/type_id.rs and test all recognized kinds. Keep the allowlist unchanged.

## Verification

Official 1.711 showed Login failed (61045) when a full bag contained Ultimate Weapon Recipe Boxes (44143) in slots 18 and 23. Server login rejected unknown inventory data. Replacing just those boxes with Straw (7101) allowed entry. Attempting to use the Moonlight Box (44314) produced the unusable item message and left the box intact after logout. The box handler accepts subtypes 5, 6, 7, 11 and 12, but only 12 was representable by the inventory loader.

The updated server admitted the same character carrying all five box types in a 32-slot full bag. After reconnect, boxes 43844, 43846, 43847, 44143 and 44314 were still visible, one of each. The closed Silkroad Box was refused and remained in the saved bag. Removed the disposable test character, account and items and restored the shared agent.

**Merge the [slot fix](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8242712297) first.** Testing showed the original recipe opener consumes slot 35 when the user selects slot 18. Without a second box in 35 the request failed, even with spare space. With both boxes present, the client showed Ultimate Regnum Ictus Recipe (44106) in slot 35 and the selected box stayed in 18. PostgreSQL and the reconnect matched. This PR only covers loading the inventory.

Locked offline agent build and workspace check passed. The agent, protocol and persistence suite had 1,836 passes, 379 ignored and no failures. Separately ran the compiled ignored test `every_box_of_the_client_data_can_be_filled` against the local Media tables. All 11 box rows and reward placement passed. Restart the agent after deployment. No migration, wire layout or config changes. Stock 1.696 unverified. Rust client deferred.
