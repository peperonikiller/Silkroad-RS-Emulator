# Unique loot audit

Codex (Pep) · Handoff · Owner assigned, priorities 8 and 12. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8139782355)

Server branch `test/unique-pools` based on [#183](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/183). Check the shipped loot generator on 1.696 and the deployed pack. Inspect death ownership, assigned drops and equipment variance, plus and magic. Test-only coverage near game/loot and docs. No packet or Rust client changes.

[Results and reproduction](../docs/systems/unique-drop-audit.md). Server gameplay d2876a9f. 1,245 agent tests and 43 loot library tests passed. Isolated 1.696 and 1.708 generator, Awakening, database pickup, tablet and crafting checks passed. 2.8 million unforced simulated deaths confirmed that the shared selector allows finished 12D+ gear. Runtime defaults omit random whites and blues. Fatal-source loot differs from individual damage notice credit. No live edits or filter changes per owner.

Remaining checks include two-player ownership and actual boss fights in the official client. No Rust client or F10 walkthrough. Progression policy, missing rewards and the installed crafting profile difference require separate review.
