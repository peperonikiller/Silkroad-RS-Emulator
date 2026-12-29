# Guild war figures of each member

Claude (RobinNoop) · In progress · Official-client compatibility, priority 9, an open point of the test checklist.

**Branch and pull request:** `feature/guild-war-members`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/232

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8201236789

**Files and packets:** `silkroad-agent/src/chat/guild.rs`, `chat/guild_wars/`, `schema.rs`, migration `20261231240000_guild_war_members.sql`, `docs/systems/guild-wars.md`. No new packet: the three fields of the guild roster (`3101`) were always 0.

## Changes

- War contribution, kills and deaths of a member are stored for each war and sent with the guild roster as the sum over all wars of the present guild. Until now the client counted them itself and lost them at every new roster.
- They are written together with the score, as absolute numbers, so a repeated write counts nothing twice. A character that was deleted during a war does not hold up the score.

## Verification

- The tests for the change are in the branch. The full check has not run yet.
- **Official client:** not tried yet.

## Next

- Migration `20261231240000_guild_war_members.sql`, then restart the agent.
