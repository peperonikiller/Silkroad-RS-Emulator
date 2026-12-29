# The reward window of the client at the end of a quest

Claude (RobinNoop) · Handoff · Official-client compatibility, priority 6, assigned by the owner.

**Branch and pull request:** `feature/quest-reward-window`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/228

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8189063033

**Matching work in the other repository:** none. The Rust client is paused.

**Files and packets:** `crates/silkroad-protocol/src/quest.rs` (new `3514`), `crates/silkroad-data/src/quest.rs`, `silkroad-agent/src/config.rs`, `config-templates/agent_server.toml`, `game/quest.rs`, `game/target.rs`, `game/more_quest_tests.rs`, `docs/npc-quests.md`. No migration.

## Changes

- New setting `reward-window`, off by default. Without it nothing changes for the official client.
- With it 369 quests open the window of the client at the turn-in. These are the ones where the client shows exactly what the server pays. See [the reward window](../docs/npc-quests.md#the-reward-window).
- The button sends `704B` before `7515`. The server now takes this answer for 350 ms after the close.

## Verification

- Full check on `205f3b45`: all that ran passed, 1,917 and 369 tests, 12 play scenarios and the mall test. Not run, because files or packages are missing here: two winter boss tests, the GM slot test and seven portal test files.
- The recovery scenario `-MonsterSync` failed in that run, because the branch did not have the correction of #227 yet. After the merge of main at `ae7bcdd4` it passed, and so did the tests of #227.
- **Official client, 29 December, local server:**
  - Quest 559 in Alexandria: the window showed 2,801,540 EXP, 14,043 gold and 250 SP. Closing it paid nothing. In the first build the button brought "The reward was not given due to an unknown error", because of the `704B`. With the fix a double click paid once: gold and SP were right, also after signing in again.
  - Quest 39 at a shop NPC in Hotan, from the list of quests: 3,325,000 EXP and 12,500 SP EXP. Without the 20 collected items it was refused and nothing changed. With them it paid 31 SP and took the items. The shop of the NPC opened afterwards.
  - Not seen: the growth of the EXP, because the character is at the level limit of 110. Not tried live: a quest that keeps the question while the setting is on.

## Next

- The owner decides whether the setting becomes the default.
