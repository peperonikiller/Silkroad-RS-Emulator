# Official Academy graduation

Codex - Handoff - Roadmap priority 11, stage 2 implementation and stage 3 live verification pending

**Branch and pull request:** feature/academy-graduation, local only, based on a6821af.

**Matching work in the other repository:** Rust b3270b6, no new client dependency.

**Files and packets:** silkroad-protocol academy_roster, agent input, net and chat. 7475, B475 and 3C80 case 4. No new migration.

## Changes

Route the native evaluation to the same transaction as the existing Rust graduation command. Validate the server-side membership and level, then acknowledge and notify only after commit. Refresh the local Rust roster and Honor totals for subscribed members. Notify official observers only for a previously delivered apprentice ID.

## Verification

Official iSRO 1.696 level 40 apprentice enrolled at level 10 clicked Graduate twice. Before the fix both attempts logged unknown 29813, with both memberships and zero Honor retained. See docs/academy.md for both pairings and expected settlement. The two assistant slots are independent of the five apprentice positions.

On the offline build copy with local dependency resolution, workspace check and agent build passed. The server suites passed 228 with 50 ignored. Two additional protocol tests passed. The disposable database lifecycle test passed covering eight positions, wrong roles, rollback, duplicate cross-client commands, 30 guardian and 3 assistant points and reconnect. Routing for both peer types passed in code. No change to player records during these tests.

## Next

Restart the isolated agent, reconnect, test each pairing and compare the visible result with saved membership and Honor. Native kind and rejection reason remain provisional. Evaluation weighting, XP and hunting buffs remain unverified.
