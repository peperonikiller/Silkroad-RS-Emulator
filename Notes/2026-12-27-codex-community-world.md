# Community, world activity and shop cart

Codex · Handoff · Owner assigned website refresh and F10 cart. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8121509709). Server branch feature/community-world from f51b50a9. [PR #159](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/159).

- Updated tools/smc/community, local admin home links, local-agent allowlist, wardrobe output, game/unique and management/admin world report, and read access to Carnival rewards. No packet change or Rust client work.
- Applied 20261231220000_world_sightings.sql following a verified backup. Deployed the matching agent and portal locally. Empty at restart. Other hosts need the migration, agent restart and portal reload.
- Ran locked silkroad-agent binary tests (1,153 passed, 281 ignored) and 42 portal/SMC tests including isolated PostgreSQL cart rollback, duplicate submission, role checks, and moderation. Checked latest-kill ordering and shard isolation in the disposable database. Exercised 35 simulated page/width combinations, quotes, saved topics, display settings and scriptless checkout. Public desktop and mobile smoke passed, with 21 live timers and eight Carnival windows.
- Open Stats, Uniques and Events, filter a boss and watch its countdown. Kill history starts at deployment. Verify the first public kill when available. Private encounters stay hidden.
- Official 1.696 walkthrough pending with owner. Open F10, add a Normal and a Premium offer, change one quantity, review both totals and clear the cart. Confirm only for an intended purchase and check the Item Chest. No real Silk spent in testing. Rust client unchanged and untested.
