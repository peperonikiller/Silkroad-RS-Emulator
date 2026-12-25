# Existing job NPCs and outfit identity

Codex · Handoff · Owner assignment, roadmap 10, stages 1–2. Stage 3 remains open.

**Branch and pull request** [fix/native-job-menus-and-identity, #44](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/44)

**Matching work** [Rust nameplates #32](https://github.com/peperonikiller/Silkroad-Rust-Client/pull/32). Server implementation 88da091c4796e486e2907d79d9bc42b26c3352df. Review the server first.

**Files and packets** Agent jobs, world spawning, target and shop, inventory, companions, visibility, party and equipment tests. Existing NPC menu, 7533/B533, movement of items and spawn formats. No new opcode or migration.

## Changes

Removed synthetic merchants. Keep existing NPCs and choose a shop model for each observer. A matching worn suit selects the transport shop at the job merchant. The regional specialty and stolen goods counters use the original town and den NPCs. Equipping refreshes affected views and closes stale shop state. Keep the raw alias in storage and use a single star for the visible name. Suit checks use Special (slot 8). Different tiers on the same side are compatible. The game data and existing packet support Hunter and Thief careers, with trading as an activity.

## Verification

Compared the local executable with the saved REA resource report and ran Ghidra read-only against a project copy. The REA executable was unavailable for a new analysis. Ghidra and the local 1.696 tables establish menu references, alias action and catalog data. The per-viewer shop mapping still needs a live comparison.

22 focused tests passed, including all 24 merchant mappings, a synthetic stored +1 trade strength modifier, removal, party sides, outfit restrictions and PostgreSQL alias conflict, promotion and leave. The plain sampled suits did not establish any fixed boost. Disposable loopback PostgreSQL 16 stopped after testing. The server workspace check passed. Protocol and persistence libraries passed 182 tests with the v657 feature and a separate SQLx build profile. Agent defaults passed 684, 113 ignored on rerun. One duplicate quest test failed on a prior run and passed separately and in the rerun. Used offline vendored sources and a low-memory agent test profile following an LLVM allocation failure.

## Next

Rebuild and restart the agent when sessions are idle. No active player testing was performed. With disposable Hunter, Thief and civilian characters, follow docs/systems/jobs.md. Check the single NPC at each location, job alias creation, rejected party equip, suit slot and bonuses, menu refresh, actual shop prices, same-side invite, opposing-side rejection, two observers and reconnect. Official 1.696 and Rust live results are pending.
