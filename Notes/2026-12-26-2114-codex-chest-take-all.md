# Item Storage Box Take All

Codex (Pep) · Handoff in [PR #133](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/133) · Owner assignment · Stages 1–3 · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8108657170) · Server fix/item-chest-take-all from 7662498.

Official client 1.696 with multiple Web Mall entries and available space. Take All leaves the rows pending where separate Take actions succeed. E98C79 passes zero for both halves to D471E0 (7558). E98D3C uses the selected serial for a single Take. Rusty matched zero against a positive row ID. Check atomic batch delivery, capacity, repeat claims and history in item_chest.rs without changing packet layout.

The zero request now locks pending rows for the signed-in account in display order across pages. Each purchase reserves its own slots in an inventory preview. Mark only the locked IDs and write the bag in one transaction. The B558 success list already carries all delivered slots. Rusty declines the whole request on insufficient space, unknown items or stale destinations. This full-batch policy is a local decision. The client archive stays unchanged.

Tested 082299a. Passed 1,071 agent tests, 208 v657 protocol tests and three isolated PostgreSQL and pack tests. Verified a Winter Hat and eleven Reverse Return Scrolls, full bag rejection, rollback on the second write, foreign and already claimed rows, retry and all 837 individual mall packages. To check in 1.696, open the Item Storage Box with two pending purchases, click Take All once and verify bag counts, Take Log and reconnect. Live visual check pending. The Rust client already reads multi-slot replies but currently only offers single Take.
