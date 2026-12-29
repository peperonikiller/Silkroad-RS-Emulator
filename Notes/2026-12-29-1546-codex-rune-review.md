# Sealed rune review and job reinforcement

Codex (Pep) · Handoff · Owner review of [#224](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/224) and job rune failure correction, server priorities 10 and 4.

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8200909629) · [Exchange handoff](2026-12-29-0217-codex-sealed-runes.md) · [Reinforcement #231](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/231) · `fix/job-rune-downgrade` · server only. Rust client paused.

## Reference check

On the 1.696 reference executable Ghidra showed the menu mask tests at 00D1C7C7 and 00D1C8F9. Options 2D and 2E select labels 48 and 49 in 00D21C90. Both click handlers write the four-byte NPC ID and one option byte to 7046 (00D2F967 and 00D2FA2B). The selection handler at 00D2E56F writes one byte to 30D4. The exchange choices request all matching seals. The English reinforcement greeting has a translation error.

The owner approved provisional uniform odds across 60 magic and five reinforcement results within each family. The packed grades correspond to job levels 20, 50, 80, 100 and 120. No confirmed server weighting table was found. Styria's two sealed rewards match the exchange. No new shop, crafting or client changes.

The client distinguishes a surviving lower level from a reset to zero in 00A406B0. The one-level penalty is the owner's server rule. The change in `silkroad-agent/src/game/alchemy/reinforce.rs` leaves the existing response format in place. See [Alchemy](../docs/alchemy.md).

## Checks

Tested #224 on 9c339807 with head 3b405e7c. All nine keeper and ticket tests passed, including the packed catalog. The contributor recorded cancellation, confirmation and reconnect on 1.706. A fresh 1.696 graphical walkthrough remains open. Use separate stock and job gear, cancel the exchange once, confirm both families, fail a job roll above +1 and check the remaining rune count and level after reconnecting.

All 1,501 regular agent tests passed on the combined tree, with 366 ignored by default. A focused run including ignored cases passed all 48 alchemy and exchange tests with the 1.696 pack and disposable PostgreSQL. A forced failure on a +7 Hunter weapon returned and persisted +6 with one of two runes left. Confirmed +0 floor, preserved magic, wrong-grade rejection, ordinary and spirit reset behavior.

#224 merged at 478f9131 with the tested tree. All 17 persistence tests and the v657 protocol suite passed.
