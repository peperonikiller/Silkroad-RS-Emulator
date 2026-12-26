# Accept zero-gold NPC sales for ordinary and bound items

Codex · In progress · Roadmap priority 1, stages 1–3. Honor the native sale price, including zero, for ordinary and bound bag items. Only used, dismissed pet scrolls with empty bags can be sold, without buyback. Protect unused scrolls and quest items.

**Branch and pull request** `fix/zero-gold-npc-sales` · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8083472357)

**Matching client work** None. Server only.

**Files and packets** Rust server only. crates/silkroad-data/src/itemdata.rs, silkroad-agent/src/game/merchant.rs, game/companions, inventory and checkout including tests, docs/npc-merchants.md. 7034/09, 7168. No changes to NPC menus or the integration branches.

## Changes

Honor the native sale price, including zero, for ordinary and bound bag items. Only used, dismissed pet scrolls with empty bags can be sold, without buyback. Protect unused scrolls and quest items.

## Verification

Check the Lacerta Bronze Staff and potion sizes against iSRO 1.696, including partial sale, buyback and rejections for pets and quests.

## Next

Verify a final empty pet sale after checking the bound partial-stack sale and reconnect.
