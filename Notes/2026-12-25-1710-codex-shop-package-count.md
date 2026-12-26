# Exclude unavailable Talisman of Exorcism offers from NPC shops

Codex · Handoff · Roadmap priority 1, stages 1–3. Match the active NPC catalog to 1.696 for the hidden Talisman of Exorcism offers. The quantity check at NPC 2008 found empty cells for all four packages, so the order limit stays unchanged.

**Branch and pull request** `fix/shop-package-count` · [Draft #78](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/78) · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8078695246)

**Matching client work** None. Server only.

**Files and packets** silkroad-agent/src/world/shop.rs, tests and docs/npc-merchants.md. Native 7034/08. No packet layout changes.

## Changes

In the official 1.696 client, Jinjin and Bajel both left the Talisman of Exorcism cells blank. The server still accepted the package rows as active stock. Keep the reference prices, token costs and quantities in the package table and exclude item 33237 when constructing the agent's active shop catalog. The same four offers repeat across 12 tabs at eight grocers. The change covers all 48 rows. Other product keys, existing talismans, buyback and order limits stay unchanged.

A missing offer reaches the existing invalid-target path before purchase planning, payment or item delivery. No new wire format.

## Verification

On cb3ff4c with a disposable level 95 character carrying 10,000 gold, five Monk's Tokens and 12 talismans, open Jinjin's Goods tab (2008, tab 1) in iSRO 1.696. Move cells 4 and 7 to the bag. No purchase prompt appeared and neither balance changed. Cell 0 opened the Return Scroll confirmation for 5,000 gold at zero tax. Buying one placed it in slot 33 and left 5,000 gold. After signing out and repositioning the test character, a new launch showed the same four visible goods at Bajel (7498) with the scroll and saved counts intact.

On server 35790e6 at Bajel, cells 4 and 7 remained blank and caused no purchase or debit. A second Return Scroll cost the displayed 5,000 gold and merged into slot 33. Another attempt at zero gold was refused. PostgreSQL showed two scrolls, five tokens, 12 talismans and zero gold. A fresh iSRO 1.696 launch matched all four saved values.

The new regression failed at NPC 2008 slot 4 before the fix. Passed `cargo check --locked --workspace`, the locked agent, protocol and persistence suite (894 passed, 123 ignored), and 20 focused checks including the 1.696 Media catalog and the PostgreSQL fixed-package rollback test. The disposable database used the existing specialty sack migration from main. The Rust client was outside scope.

## Next

Restart the updated agent. No new migration or matched client revision. Verified the two grocers above. Applying the same rule to the other six grocers is inferred from their identical event packages. An active ghost event, its enablement signal and multi-package ordering are unverified. The official client did not open a purchase prompt for the blank cells, so the exclusion was tested at the server catalog boundary.
