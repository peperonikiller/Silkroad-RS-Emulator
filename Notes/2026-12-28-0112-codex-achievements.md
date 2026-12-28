# Character achievements and equipped titles

Codex (Pep) · Handoff · Owner assigned · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8142760816)

[PR #189](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/189) · Server branch `feature/achievement-progress` includes the previously tested Botting work from [the map task](2026-12-28-0028-codex-jangan-map.md). The agent and title catalog now track all enabled goals separately from title ownership. The event hooks cover potion use, gameplay gold in both directions, current level and Fortress War settlement alongside the existing boss, trade and Battle Arena hooks. Keep the three Styria Clash goals visible until their event exists.

REA and Ghidra checks on the unmodified 1.696 client covered the catalog names and the layouts in [Titles](../docs/systems/titles.md) including 7602, B602 and 3612. The 1.696 pack test found 32 achievements, 62 conditions and 14 reward titles. Two real game windows have yet to verify the nameplates. Follow the walkthrough in Titles. The Rust client awaits that check and has no changes here.

Checked against main 4ca3b6cc. The agent, persistence and protocol suites passed 1,546 enabled tests. Eleven more isolated cases used the official packs or a disposable migrated PostgreSQL database, covering title ownership and reload, potions, gold and exchanges, war settlement and two dungeon routes. All eight portal Botting tests passed. The same catalog test passed against the server and local client packs. The optimized agent built successfully from 18c4bb6a. No new migration for this branch. Restart the agent after updating. Previous gameplay without stored counters cannot be reconstructed.

PR #186 independently touches timed titles and Fortress War. When combining, keep one victory event per character and preserve the optional reward and non-title progress paths. The owner chose gameplay payments and receipts only.
