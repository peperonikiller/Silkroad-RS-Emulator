# Parties, guilds, friends and global chat

Claude · Handoff · Official-client compatibility, assigned by the coordinator after an audit of the social systems. Correct reasons for refusals, and four missing rules.

**Branch and pull request:** `fix/party-guild-chat`, [draft PR 63](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/63) · [Shared claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8060615959)

**Matching work in the other repository:** none. The Rust client keeps working. It shows the new party and guild codes as numbers.

**Files and packets:** `game/party.rs`, `game/quest.rs`, `game/friends.rs`, `chat/guild.rs`, `chat/guild_extras`, `chat/guild_crests`, `chat/mail.rs`, `chat/global_chat.rs`. Packets B060 to B06E, B0F0 to B0F8, B302, 38F5 kind 6, 3101, 704C, 3026 kind 6, 3068 (new).

Built on the party range and roster of [an earlier change](2026-12-25-0222-codex-party-range.md).

## Changes

- Party and matching refusals name the reason. Only somebody of level 5 or more can found or list a party. See [party basics](../docs/systems/party-basics.md).
- Guild commands name the reason, and the inviter hears of a refused invitation. The roster has the last logout, and level and region follow the members who are online. See [guild extras](../docs/systems/guild-extras.md).
- Friend requests use the codes for which the client has a text.
- Global chat scrolls work. See [global chat](../docs/systems/global-chat.md).
- A party that shares experience and items shares quest kills and takes turns with quest items.
- The other members read who got a shared item (`3068`).
- Guild letters need guild level 3, a guild crest level 4 and an alliance crest level 5. Existing crests stay.

Nothing changes in the database schema.

## Verification

- 1,010 regular tests, 126 opt-in tests with PostgreSQL and the client data, 19 control panel tests and all ten recovery scenarios passed on main `ca9c9a0`.
- `Test-Recovery1696.ps1 -Party -Attendance -PartyLoot` and `-Quests` passed. The first one also checks the level rule and `3068` on both sides.
- Three official 1.696 clients on the local server, in a build together with the other open branches: party invitations below level 5, declined, ignored for 30 seconds and accepted; a declined guild invitation; the three friend texts; region, level and logout in the guild member list; a global scroll read by all three, and refused while dead; experience, items and a quest kill shared nearby and not shared 120 m apart; the text about shared loot for tokens.
- Pending in the official client: an item link in a global scroll, guild letters and crests below the needed level, turns with quest items, refused expulsions. The Rust client was not used.

## Next

- Check the pending points with two official clients. The steps are at the end of each page.
- For the owner to decide: the vote against a master, the strength of party monsters, the party experience bonus, the waiting times after leaving a guild, and sharing gold.
- The VIP scrolls (type 3,3,3,22) write in the normal colour. Kind 19 is probably theirs, but this is not proven, and the Rust client needs a change first.
- The day of the highest level is not stored, so the mark for a new level in the guild window ends with the next roster.
