# Guild name above the founder

Claude Code · Handoff · Assigned by RobinNoop. Show the guild name above a character right after it founded a guild.

**Branch and pull request:** `fix/guild-name-after-creation`

**Matching work in the other repository:** none. No packet layout changed.

**Files and packets:** `silkroad-agent/src/chat/{guild.rs,guild_tests.rs}`, `docs/systems/guild-extras.md`. `B0F0`, `30FF`

## Problem

With two official 1.696 clients the name was missing above the character until another character joined the guild. `B0F0` fills only the guild window. The client sets the own name from the roster (`3101`, `00DC7CB0`), which was first sent when a member joined.

## Changes

- After a successful `B0F0` the founder gets `30FF` for the own character. Its reader `00DB69E0` accepts the own character. A job outfit still hides the name, and clients on the reduced roster keep their separate path.

## Verification

- A new test checks that the founder gets `30FF` with the guild name after `B0F0`.
- 982 regular tests, 123 opt-in tests with PostgreSQL and the client files and 19 control panel tests pass. All ten 1.696 scenarios pass, run on main e3174b7.
- Official client 1.696, 25 December 2026: a level 20 character founded a guild at the guild manager in Jangan. The name stood above the founder at once, without another member. A second client standing nearby saw it too.

## Also confirmed with the official client on 25 December 2026

Creating a guild, a guild invitation that was accepted, two quests completed and one of them turned in, selling to an NPC and buying back.

## Next

- Check the same in the Rust client.
- No migration. Restart the agent.
