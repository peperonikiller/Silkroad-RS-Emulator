# Parties, guilds, friends and global chat

Claude · In progress · Official-client compatibility, assigned by the coordinator after an audit of the social systems. Correct reasons for refusals, and four missing rules.

**Branch and pull request:** `fix/party-guild-chat`, not opened yet · [Shared claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8060615959)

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

- Tests for parties, guilds, chat, friends, quests, pets and inventory, with client data and an empty database: 346 passed, 3 failed. `packed_quest_routes` needs a local `configs/agent_server.toml`. `a_full_bag_changes_nothing` and `giving_up_takes_every_item_back` fail only in one process with many other tests, also in a branch without these changes. They pass when `more_quest_tests` runs alone.
- `Test-Recovery1696.ps1 -Party -Attendance -PartyLoot` and `-Quests` passed. The first one now checks the level rule and `3068` on both sides.
- Pending: the official client and the Rust client were not used.

## Next

- Check it with two official clients. The steps are at the end of each page.
- For the owner to decide: the vote against a master, the strength of party monsters, the party experience bonus, the waiting times after leaving a guild, and sharing gold.
- The VIP scrolls (type 3,3,3,22) write in the normal colour. Kind 19 is probably theirs, but this is not proven, and the Rust client needs a change first.
- The day of the highest level is not stored, so the mark for a new level in the guild window ends with the next roster.
