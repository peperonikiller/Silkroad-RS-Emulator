# Specialty Goods Boxes in Player Management and named encounter drops

Codex · Handoff · Owner assignment, priority 10 stages 1–2 verified in tests, stage 3 pending · [Board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8172688783)

Server only on feature/admin-specialty-pouch, building on the installed job gate fix. Share game/jobs/sack.rs capacity with management/admin/players.rs. Show current and free space, add an amount or fill the pouch in tools/smc/ui/local.*. Check receipts, history, offline protection, validation and documentation. No new client packets.

Additional owner assignment, separate commit. Check assigned drops for Roc, Medusa, Forgotten World, Jupiter and Job Temple in configs/loot, crates/silkroad-loot, agent loot tests and documentation. Keep ordinary gear progression intact and all private database files local.

Installed locally through e4cf56b1, including the earlier job gate fix. The website shows saved pouch space and requires an offline account. The game agent rechecks the selected character, revision and capacity before granting. The new encounter configuration adds 142 assignments in 29 groups. Existing estimates and the ordinary 11D ceiling remain in place. See [drop audit](../docs/systems/unique-drop-audit.md) for exceptions and assumptions.

Passed 1,461 default game agent tests, seven targeted pack/database checks against isolated data, 47 loot tests and 36 dashboard tests. Verified the installed build, cluster and served panel after the warned restart. No live grants or boss kills. Pending official client checks are a confirmed test grant followed by login and a boss drop pickup. No Rust client changes or tests. [PR #215](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/215) includes the job gate fix and integrates the quest changes from #212.
