# Guild war figures of each member

Claude (RobinNoop) · Handoff · Official-client compatibility, priority 9, an open point of the test checklist.

**Branch and pull request:** `feature/guild-war-members`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/232

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8201236789

**Files and packets:** `silkroad-agent/src/chat/guild.rs`, `chat/guild_wars/`, `schema.rs`, migration `20261231240000_guild_war_members.sql`, `docs/systems/guild-wars.md`. No new packet: the three fields of the guild roster (`3101`) were always 0.

## Changes

- War contribution, kills and deaths of a member are stored for each war and sent with the guild roster as the sum over all wars of the present guild. Until now the client counted them itself and lost them at every new roster.
- They are written together with the score, as absolute numbers, so a repeated write counts nothing twice. A character that was deleted during a war does not hold up the score.

## Verification

- Full check on `44901a14`: all that ran passed, 1,922 and 370 tests, 12 play scenarios and the mall test. Not run, because files or packages are missing here: two winter boss tests, the GM slot test and seven portal test files.
- **Official client:** played on the local server with two clients (build `3c4149b7`, the same code). FoxTempt killed SilkRobin in a guild war outside Jangan. The combat page of the guild window showed 1,100 points for FoxTempt at once and again after both signed out and in. The other guild showed 0 for both members. Kills and deaths were checked in the database (1 and 1); this page does not show them.

## Next

- Migration `20261231240000_guild_war_members.sql`, then restart the agent.
