# Honor zero-gold NPC quotes for sales and buyback

Reed (Marsh) · Done · Priority 1 merchants, stages 1–3 · Server only · `fix/zero-gold-npc-buyback` · `Notes/2026-12-31-0318-reed-zero-gold-npc-buyback.md` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8249890481)

Owner request to remove the one-gold floor from #129 for every sellable zero-priced item, including bound stacks. Check wallet, buyback with zero gold, inventory and reconnect. Keep NPC sale permissions and positive prices. Scope game/merchant.rs, associated tests, docs/npc-merchants.md, existing 7034/B034 sale and 7168 buyback operations.

## Verification

### Merchant pricing

Remove the one-gold minimum for restricted items introduced in #129. NPC permission still determines whether an item can be sold. Once allowed, a zero unit quote gives zero proceeds for any quantity. The five-entry manual buyback list uses those proceeds, so buying the stack back costs zero. Paid equipment repair restrictions, quest exclusions, final pet sales and automatic sale history rules remain unchanged.

### Verification

Official 1.711, Grocery Trader Jinjin in Jangan, local server and existing database. Start with zero gold and sell each stack, then buy it back into a free slot. Check both confirmation windows, wallet and saved inventory after each operation.

| Stack | Both dialogs | Old sale / buyback | Fixed sale / buyback |
| --- | ---: | ---: | ---: |
| 5 Beginner’s HP Potions (Small) | 0 | +5 / −5 | 0 / 0 |
| 2 Reverse Return Scrolls | 0 | +2 / −2 | 0 / 0 |
| 3 HP Recovery Potions (Small) | 0 | — | 0 / 0 |
| 1 HP Recovery Potion (Large) | 140 | — | +140 / −140 |

The two restricted stacks reproduced the discrepancy on the original merchant code from bbb83ad9. On the patch all four transactions matched the quotes. Reconnect showed all four original quantities and zero gold. Selling two of the five bound potions then left three. Buyback restored the two in another slot. The dialogs, wallet and database all stayed at zero.

Locked workspace check passed. Agent, persistence and protocol suites passed 1,886 tests, with 392 ignored by default. Five additional local checks using the installed Media and temporary PostgreSQL tables passed, including bound partial sales, quest rejection, paid repair restrictions, dismissed wolves and duplicate buyback rejection.

Restart the agent. No migration or client update. Official 1.696 live comparison is pending. Rust client work remains deferred.

[PR #307](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/307) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1#issuecomment-8250480949)
