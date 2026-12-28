# The end of the White Viper story, quests 304 to 312

Claude (RobinNoop) · In progress · Roadmap "official-client compatibility", assigned by the owner. The last nine quests of the chain in the Tomb of Qin-Shi are playable from the offer to the reward.

**Branch and pull request:** `feature/baekryoung-finale`, based on `feature/quest-chains` (https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/178). Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8138851595

**Matching work in the other repository:** none. The Rust client does not know the spawn form of the quest companions yet (types 1.2.3.7 and 1.2.3.8).

**Files and packets:** new `silkroad-agent/src/game/instance/scene.rs`, small changes in `game/instance/{vault,door,data,keep,mod}.rs`, `game/{quest,quest_pages,berserk_quests,death,visibility}.rs`, `crates/silkroad-protocol/src/spawn.rs`, `tools/{more_quests,unoffered_quests}.py`, the quest docs. Spawn packets 3015 and 3019: a new form for quest companions. No migration.

## Changes

In work.

## Verification

Nothing yet.

## Next

See the claim.
