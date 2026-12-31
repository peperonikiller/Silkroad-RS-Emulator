# Restore the crafted title item on login

Reed (Marsh) · Handoff · Priority 1 · Inventory · Title item login · Stages 1–3 · Server only · `fix/crest-inventory-login` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8243137792)

Check official login with item 44137, the crafted crest for title 284. Its 3/3/12/10 subtype is handled by the title system but missing from inventory decoding. Scope is the server’s type_id.rs, item loading and regression tests, not the grant rules or other title work. No Rust client changes.

## Verification

Reproduced login error 61045 on the local server with one Masterful Inscription (44137) in slot 17. A control character with Crest of Justice (41315) loaded. The supported title crest was missing from the server's consumable subtype table.

After adding subtype 10, the official 1.711 client loaded the level 110 character from the same local PostgreSQL database. Its inventory showed the Masterful Inscription tooltip and the Ruler of Flames title. After Restart the same slot still held one 44137. This tests loading, without consuming the crest or changing title grants. Removed both test characters and their inventory.

Combined local check 215f8616 on 236e9a6f included the crest, quest label and pet pickup fixes. Workspace check passed. The locked server suite passed 1,584 agent, 18 persistence and 246 protocol tests. 382 opt-in tests were skipped. Official client checks used the local 1.711 pack. Stock 1.696 remains unverified. Restart the rebuilt agent. No migration, client asset or Rust client change.
