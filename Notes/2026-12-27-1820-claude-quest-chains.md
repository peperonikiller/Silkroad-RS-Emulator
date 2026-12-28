# Quests up to level 110 that are still closed

Claude (RobinNoop) · Handoff · Roadmap "official-client compatibility", assigned by the owner. Every quest up to level 110 is playable from the offer to the reward, or the index says precisely why not.

**Branch and pull request:** `feature/quest-chains`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/178 (draft). Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8133005391

**Matching work in the other repository:** none. The Rust client does not know the new spawn form of a captured monster yet (type 1.2.3.6, see below).

**Files and packets:** `silkroad-agent/src/game/{quest,quest_pages,captive_quests,more_quests,berserk_quests}*.rs`, `silkroad-agent/src/game/instance/` (new `vault.rs`), `crates/silkroad-agent-persistence/src/character/quest.rs`, `tools/{more_quests,unoffered_quests,quest_coverage}.py`, the quest docs. Spawn packets 3015 and 3019: a new form for quest companions. Migration `20261231234000_quest_times.sql`. Quests 556 to 558 belong to the branch `feature/remaining-temples` and stay as they are.

## Changes

28 more quests can be played: 39 to 43, 128 to 131, 137 to 142, 265, 276, 277, 286, 287, 294, 298 to 303 and 418. New are living monsters that follow their captor, quests with a clock, items that work in one place, and fights of a party in a map of its own (`quest_fights` under `[game.systems]`). The index counts the genie quests too: 951 available. 45 quests up to level 110 stay closed or cannot be started, each with its reason in `docs/quest-coverage.tsv`.

## Verification

Full local check on commit 87ca230 passed: 1600 default tests, 316 with client data or database, 12 play scenarios. Not run: two winter event tests (need a newer Media.pk2), one GM test, 7 portal test files (npm packages missing). Not tested in the official client or in the Rust client.

## Next

- Official client: steps 13 to 15 in `docs/npc-quests.md` and the steps in `docs/systems/quest-fights.md`, with a second player. The look of a captive comes from the program code only.
- Rust client: read the spawn form of type 1.2.3.6.
- Migration `20261231234000_quest_times.sql` and a restart of the agent.
- Owner: whether the weekend gift of So-Ok (420 to 423) runs, and the local numbers.
