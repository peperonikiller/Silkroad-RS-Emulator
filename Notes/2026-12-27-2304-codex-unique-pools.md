# Unique loot and progression

Codex (Pep) · Handoff · Owner assignment, priorities 8 and 12. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8139782355)

[PR #185](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/185). Server branch `test/unique-pools` on [#183](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/183). [Audit, configuration and reproduction](../docs/systems/unique-drop-audit.md). The baseline audit demonstrated finished 12D–17D drops despite existing Awakening links. The follow-up changes `crates/silkroad-loot`, `configs/loot`, agent loot and drop handling, tests and docs. Class buckets stop at 33. No set equipment in shared rolls. Independent Temple, Shipwreck and progression rolls. No new packet, recipe or client change for loot.

Combined server check at aa6540fb includes #169, #170, #179 (including #181), #183, #184 and the loot changes. Preserve both the Thief dismount at the gate and route interruption on a blocked crossing. Deployment requires the additive fortress cave migration from #184, two area assignments, matching loot profiles and a warned game restart.

Verify with the locked agent, loot, protocol and data tests, the two local pack paths separately, and a temporary migrated PostgreSQL database. No live kills or test rewards. A two-player official walkthrough, client-side ground ownership display and Rust client testing remain open. Leave F10 to the owner. General equipment stat switches and party ownership policy are unchanged.

The combined agent passed 1,262 default tests. All 45 loot tests passed. On 1.696 and 1.708 the independent simulations covered 2.8 million deaths and 107,342 equipment drops with zero above 11D. Forced Seal rolls confirmed the Chinese Nova ring at both raids and all six Temple bosses. Both packs passed the Awakening, smith, pickup, cave gate and fortress transaction checks. Rates are local tuning.
