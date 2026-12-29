# Specialty Goods Boxes in Player Management

Codex · In progress · Owner assignment, priority 10 stages 1–3 · [Board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8172688783)

Server only on feature/admin-specialty-pouch, building on the installed job gate fix. Share game/jobs/sack.rs capacity with management/admin/players.rs. Show current and free space, add an amount or fill the pouch in tools/smc/ui/local.*. Check receipts, history, offline protection, validation and documentation. No new client packets.

Additional owner assignment, separate commit. Check assigned drops for Roc, Medusa, Forgotten World, Jupiter and Job Temple in configs/loot, crates/silkroad-loot, agent loot tests and documentation. Keep ordinary gear progression intact and all private database files local.
