# Repair-invalid Fellow equipment

Codex (Marsh) · Handoff · Priority 1, stages 1–3. Compare smith repairs on worn Fellow gear and bagged gear.

**Branch and pull request** `fix/fellow-repair-invalid` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8130983031) · [PR #169](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/169)

**Matching work in the other repository** None. Server only.

**Files and packets** `silkroad-agent/src/game/companions/fellow/{gear,tests}.rs`, `docs/systems/fellow-pets.md`, `7547/B547`.

## Verification

At Protector Trader Mrs Jang in Jangan, choose Repair and click a worn Charm of Bravery marked Repair invalid. The official client here reports 1.706. At level 80 on `5f91308`, the click spent 430 of 100,000 gold and saved the charm as full. The patched agent rejects the request before pricing or queuing a save. The tooltip stayed at 70/305 with the same option and the wallet stayed at 100,000, as with the bagged copy.

The ordinary worn Scale of Bravery still repaired. The server charged 30 gold and saved full durability. After a fresh login, screenshots and local PostgreSQL confirmed the restricted charm stayed at 70 with the same option and the balance was 99,970. The scale showed 100/183 even though the server considered it full. The equivalent bagged scale quoted 113 for 70/183. That separate maximum durability discrepancy remains open.

The asset-backed smith regression failed before the fix and passed after it. It checks free and paid refusals, insufficient gold, rollback and ordinary payment. The locked workspace check and agent, protocol and agent persistence suites passed (1,394 default tests). Restart the agent. No migration for this change. Rust client outside scope. Official 1.696 remains untested here.
