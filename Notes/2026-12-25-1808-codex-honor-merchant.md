# Match NPC pricing for Honor weapons

Codex · Handoff · Roadmap priority 1, stages 1–3. Match 1.696 NPC sales and buyback for Honor weapons, including the one-gold quote at zero displayed repairs. Builds on [server #80](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/80) for the one-gold price path.

**Branch and pull request** `fix/honor-merchant` · [Draft #82](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/82) · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8079749251)

**Matching client work** None. Server only.

**Files and packets** crates/silkroad-data/src/itemdata.rs, silkroad-agent/src/game/merchant.rs, alchemy/stones.rs, tests and docs/npc-merchants.md. Sale 7034/09 and buyback 7168.

## Changes

The data reader required permission for player exchange before it would load an NPC price for an Honor weapon. Use the existing Honor weapon classification in both parsing and repair handling. For bound, non-cash Honor weapons, retain the vendor price when the NPC sale flag is set and the price is positive. Player exchange and storage checks are unchanged. Use the existing sale and buyback transactions. Price a sellable Honor weapon with zero displayed repairs (stored MATTR_REPAIR value 1) at one gold. An absent option or a stored value of 2 keeps the ordinary price.

## Verification

On server cb3ff4c at Balbardo, start a disposable level 95 character with 9,832 gold and two +2 Dame Blades (23388) at durability 7, variance zero. One has option 241 with stored value 2, the other has no option. Both 1.696 tooltips show character binding and both sale confirmations quote 1,080,000 gold. Confirming either sale returned “The selected item is indisposable.” The original item rows and wallet stayed unchanged.

On server 69ccc89, sell each blade and buy it back before selling the next. With one displayed repair or no repair option, the official 1.696 sale and buyback dialogs each quoted 1,080,000 gold. The wallet rose to 1,089,832 and returned to 9,832 in both cases. For a third +2 Dame Blade with option 241 set to 1, the client displayed zero repairs and quoted 1 gold both ways. The wallet rose to 9,833 and returned to 9,832. PostgreSQL matched all six transactions. After a fresh official client launch and login, all three character-bound blades retained their slots, upgrades, 7/78 durability and distinct repair options. The wallet still held 9,832 gold.

The new parser regression failed on the old code. The locked workspace check passed. Across agent, agent persistence, protocol and data, 918 tests passed and 126 were ignored. All 21 focused tests passed with local 1.696 Media and disposable PostgreSQL, including duplicate sale and buyback checks. No Rust client work or testing.

## Next

Merge [server #80](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/80) (e7846ba) first, retarget this draft to main and restart the updated agent after deployment. No migration or matched client change. Live coverage is limited to the European Dame Blade. The Chinese sword was checked with packed data. Extending the behavior to all 84 Honor weapons is an inference from their shared flags. Repair charge consumption remains a separate question.
