# Respect the non-repairable equipment option

Codex · Handoff · Roadmap priority 1, stages 1–3. Check MATTR_NOT_REPARABLE against the official 1.696 repair UI and keep prohibited charges out of checkout.

**Branch and pull request** `fix/nonrepairable-gear` · [Draft #79](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/79) · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8079046075)

**Matching client work** None. Server only.

**Files and packets** silkroad-agent/src/game/inventory.rs, alchemy/stones/stats.rs, alchemy/stones/tests.rs, repair tests and docs/npc-merchants.md. NPC repairs and portable hammer.

## Changes

The agent previously treated the restricted sword like an ordinary sword. Read MATTR_NOT_REPARABLE through the 1.696 magic option catalog, apply the fixed +400% maximum durability once, and skip that item before quoting a gold price or using an Honor repair charge. Single repair, Repair All and repair hammers use this same eligibility check. Restricted equipment still wears and can break.

## Verification

At Balbardo on cb3ff4c, start a level 95 character with 10,000 gold, three hammers and two +2 Sagittarius Long Swords (10775, variance 0, durability 7). Give only the first sword option 65, value 1. In official iSRO 1.696 the tooltips read 7/235 with Repair invalid and 7/47. Repair All quoted 168 gold. The old server took 336, leaving 9,664, and incorrectly raised the restricted sword to 47/235.

On 4e10428 with both swords reset to seven, single repair showed the unrepairable message and left 10,000 gold. Repair All quoted and took 168. Repeating Repair All and confirming a repair hammer both returned “No item needs repairing.” A fresh official launch showed the restricted sword at 7/235, the other at 47/47, 9,832 gold and all three hammers. PostgreSQL matched, including the intact restriction on slot 34.

Passed `cargo check --locked --workspace` and the locked agent, persistence and protocol test suite (894 passed, 124 ignored). All eight focused repair checks passed with the 1.696 archive and disposable PostgreSQL, including paid and free NPC repairs, Honor charges, broken equipment and hammer persistence. Server only. The Rust client was outside scope.

## Next

Restart the agent after deployment. No migration, client change or packet change required. Other durability modifiers combined with this option were not compared in 1.696. Prices for selling and buying back restricted equipment remain a separate check.
