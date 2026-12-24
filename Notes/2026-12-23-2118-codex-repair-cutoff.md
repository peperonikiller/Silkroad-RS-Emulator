# Repair fee cutoff and missing shop buttons

Codex · Handoff · Roadmap 1, stages 1 to 4. Check the level 72 and 73 NPC repair boundary and the official merchant controls.

**Branch and pull request:** fix/npc-repair-menu, local
**Matching work in the other repository:** no Rust changes
**Files and packets:** world/data.rs, game/inventory.rs, game/merchant.rs, game/checkout_tests.rs, protocol world.rs, npc_menu_probe.rs and docs/npc-merchants.md. B045, 703E, B03E and 3052.

## Changes

Advertise repair bit 4 on shops using the same vendor predicate as the repair handler. Test the serialized smith menu, armor vendors, nonrepair merchants, shopless NPCs and database commits at highest levels 72 and 73. See docs/npc-merchants.md for reproduction.

## Verification

- On the isolated 1.696 setup, a level 73 European character approached Balbardo with 62 gold, a +3 sword at 40/47 and a +2 dagger at 56/66. Opening trade gave the weapon tabs and buyback cells, with no repair controls. The agent sent 0x40000007.
- Server base 894ca4a with offline dependency overrides in a disposable copy. Workspace and probe checks passed. Default suites passed 315 with 58 ignored. Focused selection passed 32 including packed data and temporary PostgreSQL tests. These sets overlap.
- Existing Rust test build from the Academy branch passed 13 relevant checks including the packed price fixture. The live agent is the isolated Academy build based on 6ce81db with the same menu change. No player database migration. Rebuild and restart the agent to pick up the mask.

- After the restart, Balbardo sent 0x40000017. Both controls appeared. The official Repair All dialog quoted 62. A single sword repair left 33 gold, then Repair All left zero. Both saved item rows had full durability and retained +3 and +2. The tester reported that paid repairs persisted. The level 72 character repaired both for zero with an empty wallet. Both sets of saved rows remained full after logout.
- Sold six daggers at 475 each. Reopening the shop retained the sale history. The third slot showed a +4 dagger, 77/83, quoted at 475. Restoring it left four entries and 102,375 gold in the UI and wallet. The restored item retained variance 528 and durability 77 in bag slot 17.
- After logout and a new login, the official 1.696 shop showed five empty buyback slots, the recovered dagger in the first bag cell and 102,375 gold. PostgreSQL confirmed a single +4 dagger (10739, variance 528, durability 77) in slot 17 and the same balance. Both repair buttons remained visible.
- Integrated onto 56bd456. All 49 migrations ran on a fresh local database. Offline workspace and npc_menu_probe checks passed. The agent, persistence and protocol suites passed 587 with 82 ignored. The overlapping focused selection passed 41 with packed data and PostgreSQL enabled.

## Rust UI and combat verification

On the same isolated Academy agent with the menu patch, repeat the Balbardo cases above with fresh characters in the Rust desktop client.

- At 73, the equipped sword cost 29, leaving 33 for Repair All. At 72, Repair All quoted zero for two damaged items and worked with zero gold. Both saved full condition. Repeat Repair All showed no repairs needed, including after reconnecting the paid character.
- After a missed click, reset only the offline sales fixture. Sell +1 through +6 in order. Five entries remained at 102,850 gold. Reopen the shop and recover the third entry for 475. Four entries remained. Reconnecting cleared the history and retained 102,375 gold and one +4 dagger in slot 17 with variance 528 and durability 77/83.
- Start all eight equipped items at 10 condition. Use V and Space against a level 59 Yeti. At 92 outgoing hits the sword still had 10. At 100 it had 9. The Rust tooltip read 9/62. End at 126 hits. Reconnect at the Bandit camp without attacking. Of 319 incoming events, 40 were blocks and 279 dealt damage. Helmet and chest each fell to 9/91. Other defensive items stayed at 10 and the sword stayed at 9. Saved rows matched and the sword and chest tooltips persisted on reconnect in town.
- Four focused agent wear tests passed including the packed-data passive snapshot case. The 100-hit interval is local policy. No client code change or migration needed.

## Next

Replay on the integrated revision, check live combat wear in official 1.696 and repeat at a second merchant.
