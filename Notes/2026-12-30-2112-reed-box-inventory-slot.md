# Open the selected box

Reed (Marsh) · Handoff · Priority 1 · Inventory · Box selection · Stages 1–3 · Server only · `fix/box-inventory-slot` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8242712297)

Use the transmitted inventory slot for 0x7680 kinds 7 and 8 in the server, protocol comments, item_boxes tests and docs. In official 1.711, clicking a recipe box at 18 consumed a second one at 35. The client applies the 17-slot offset in both writers. Verify a full bag and a spare slot, closed-box rejection and reconnect. Separate from the inventory type mapping. No Rust client work.

## Verification

With the [box loader](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/278) active, a full bag with a recipe box at 18 and Straw at 35 produced the unusable item message. Moving a second box to 35 and selecting 18 gave a recipe in 35 while 18 remained unopened. After merging two stacks to make space, the first box still failed. The official 1.711 client adds 17 before sending the slot for kind 7 at 008878F6 and kind 8 at 00887A20. The agent was adding 17 again.

Tested both changes together on acc5259f with the official client and local PostgreSQL. Put a recipe box in slots 18 and 35, a closed Moonlight Box in 19 and fill the other 29 cells with one Straw each. Open 18. The Ultimate Regnum Ictus Recipe (44106) appeared there and 35 stayed intact. Merge 26 into 27 and open 35. The Ultimate Heaven’s Crow Recipe (44108) took the free slot 26 and 35 became empty. Both names appeared in tooltips. A separate reward message was not confirmed.

Moonlight Box use was refused and preserved the item under default settings. After reconnect both recipes, all 29 Straw and the closed box matched the database. No recipe boxes remained. Removed the disposable account and character and restored the previous agent. No positive Moonlight reward test or stock 1.696 run. Rust client deferred.

Combined locked offline build, workspace check, agent, protocol and persistence suites (1,841 passed, 382 ignored) and the separate packed-item box test passed. Merge this before #278 and restart the agent. No migration, config or packet layout changes.
