# Remaining quests up to level 110

Claude · Handoff · Assigned by the owner. The server offers 706 of the 996 quests up to level 110, 222 more than before. Two kill credit faults are fixed.

**Branch and pull request:** `feature/remaining-quests`, [pull request 37](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/37)

**Matching work in the other repository:** none, server only. No packet type changed.

**Files and packets:** `silkroad-agent/src/game/quest.rs`, `more_quests.rs`, `more_quests_data.rs` (generated), `status.rs`, `jobs/robbery.rs`, `crates/silkroad-agent-persistence/src/character/quest.rs`, `schema.rs`, `tools/more_quests.py`, `tools/unoffered_quests.py`, `tools/quest_coverage.py`, migration `20261229000029_quest_repeats.sql`. Existing quest packets only

## Changes

- A kill by poison, burn or bleeding counts for quests. Quest 539 counts Apis, who is a named boss.
- 222 further quests: Tomb of Qin-Shi, Roc Mountain, Taklamakan, Egypt, job quests, daily quests and a few others.
- New on the server: repeat limits, daily quests, job terms with Safe Mode, errands to other people, partial turn-ins and things done outside of a quest.
- The quest index has a reason for each of the 542 quests that are not offered.

Rules, local choices and the list of what is missing: [NPC quests](../docs/npc-quests.md).

## Verification

Run on Windows with the real client files:

- All library and binary tests of the workspace: 1022 passed, 0 failed. `silkroad-packet-display` was left out, it cannot link on this PC. The packet registry test is part of this.
- Integration tests of `silkroad-protocol`, `silkroad-data` and `silkroad-starter-gear`: 60 passed, 0 failed.
- One of these tests walks each of the 222 new rules from accept to reward in memory. Others cover limits, daily quests, giving up, a full bag, duplicate requests, relogin, jobs, Safe Mode and a failed write.
- Ignored agent tests that need client files: 60 passed, each in its own process. Among them: every giver and receiver has a talk entry, every target spawns on ground that exists, `packed_quest_routes` with 706 quests, and `full_schedule` with all systems on and off.
- `--check` of `regional_quests.py`, `egypt_quests.py`, `goods_supplier.py` and `more_quests.py`: passed.
- `cargo check --locked --workspace`, and the agent without default features: passed.

Not run: every test that needs PostgreSQL (48 in the agent and 5 integration tests), so the migration and the new SQL have never met a database. No live test. The example `recovery_probe` does not compile, which this change did not cause.

**Official client:** not tested. The code tests do not prove that it accepts the dialogues. The steps are at the end of [NPC quests](../docs/npc-quests.md#test-with-the-official-client).

**Rust client:** not changed and not tested.

## Next

1. Apply migration `20261229000029` and restart the agent. The agent does not start without it.
2. Run the PostgreSQL tests, above all `silkroad-agent/tests/jangan_quests.rs`, and the steps with the official client.
3. Owner: is midnight UTC the right change of day, and how should the daily skill points grow?
4. Owner: should champions, giants and party monsters count for ordinary targets?
5. Owner: may the trader of a transport with goods be robbed in Safe Mode?
6. Owner: quest 39 gives 4 days. Real days or game days?
7. Owner: quests 659 and 663 speak of the Blue Berserk of the Test Arena. Offer them without it?
8. Owner: quests 211 to 213 are for merchants only, a job the server does not have.
