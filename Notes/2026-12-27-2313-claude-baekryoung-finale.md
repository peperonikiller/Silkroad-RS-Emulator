# The end of the White Viper story, quests 304 to 312

Claude (RobinNoop) · Handoff · Roadmap "official-client compatibility", assigned by the owner. The last nine quests of the chain in the Tomb of Qin-Shi are playable from the offer to the reward.

**Branch and pull request:** `feature/baekryoung-finale`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/191 (draft). Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8138851595

**Matching work in the other repository:** none. The Rust client does not know the spawn form of the quest companions yet (types 1.2.3.7 and 1.2.3.8).

**Files and packets:** new `silkroad-agent/src/game/instance/scene.rs`, small changes in `game/instance/{vault,door,data,keep,mod}.rs`, `game/{quest,quest_pages,berserk_quests,death,visibility}.rs`, `crates/silkroad-protocol/src/spawn.rs`, `tools/{more_quests,unoffered_quests}.py`, the quest docs. Spawn packets 3015 and 3019: a new form for quest companions. No migration.

## Changes

Quests 304 to 312 can be played. New are scenes for one player in a copy of the fifth tomb level: the duel with ShinMoo (304), the escape with him (307, 308) and the way to him with WalYoung (310). 311 is a fifth fight of a party in the existing engine. The others use the normal quest rules. The switch is `quest-fights`. `docs/systems/white-viper.md` says what was read from the client, what is inferred and what is a local choice.

## Verification

Full local check on commit 656b28f8 passed: 1716 default tests, 327 with client data or database, and the play scenarios. A test finds the way on foot from ShinMoo to the exit on the real map. Not run: two winter event tests (need a newer Media.pk2), one GM test, 7 portal test files (npm packages missing). Not tested in the official client or in the Rust client.

## Next

- Official client: the steps in `docs/systems/white-viper.md`. The look of a companion (types 1.2.3.7 and 1.2.3.8) comes from the program code only.
- Rust client: read the spawn form of these companions.
- A restart of the agent. No migration.
- Owner: the numbers in "Local choices", above all the 60 minutes for the three foes of 311 (257 million HP together).
