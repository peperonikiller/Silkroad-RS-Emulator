# Weekend gifts once per account

Claude (RobinNoop) · Handoff · Roadmap "official-client compatibility", decided by the owner. Follow-up to #180, which was merged before this part was pushed.

**Branch and pull request:** `fix/weekend-gifts-per-account`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/190 (draft). Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8142288181

**Matching work in the other repository:** none. No new packets.

**Files:** `crates/silkroad-agent-persistence/src/character/{mod,postgres,quest}.rs`, `silkroad-agent/src/game/{quest,weekend_gifts,item_boxes}.rs`, `config.rs`, `schema.rs`, tests, configuration template and docs.

## Changes

- Each of the quests 420 to 423 counts once per account and day. It counts when the scrolls are handed over, in the same transaction, in `account_event_claims`. No migration. Rules: `docs/npc-quests.md`.
- After its hour a gift is neither offered nor handed over, also after a new login.
- The Ultimate Weapon Recipe Box opens by default, as the owner decided.
- The agent does not start without the migration `20261231230500_fortress_defences`. `schema.rs` looks for it now.

## Verification

Full local check on commit 5084a110, which contains main 4ca3b6cc, passed: 1704 default tests, 327 with client data or database, 12 play scenarios. Not run: two winter event tests (need a newer Media.pk2), one GM test (needs a prepared character), 7 portal test files (npm packages missing). Not tested in the official client or in the Rust client.

## Next

- Official client: step 16 in `docs/npc-quests.md`, with two characters of one account.
- Turn-ins that characters stored before this change do not count for the account.
