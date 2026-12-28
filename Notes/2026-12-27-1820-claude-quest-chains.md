# Quests up to level 110 that are still closed

Claude (RobinNoop) · In progress · Roadmap "official-client compatibility", assigned by the owner. Every quest up to level 110 is playable from the offer to the reward, or the index says precisely why not.

**Branch and pull request:** `feature/quest-chains`, no pull request yet. Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8133005391

**Matching work in the other repository:** none. The Rust client does not know the new spawn form of a captured monster yet (type 1.2.3.6, see below).

**Files and packets:** `silkroad-agent/src/game/{quest,quest_pages,captive_quests,more_quests,berserk_quests}*.rs`, `silkroad-agent/src/game/instance/` (new `vault.rs`), `crates/silkroad-agent-persistence/src/character/quest.rs`, `tools/{more_quests,unoffered_quests,quest_coverage}.py`, the quest docs. Spawn packets 3015 and 3019: a new form for quest companions. Migration `20261231234000_quest_times.sql`. Quests 556 to 558 belong to the branch `feature/remaining-temples` and stay as they are.

## Changes

In progress.

## Verification

Nothing run yet.

## Next

Build and tests, then the pull request.
