# Guild extras

Switch: `guild-extras` under `[game.systems]`, on by default. While it is off, the requests on this page are ignored without a reply and rosters look as before.

It adds the guild notice, guild points, guild levels, member titles, guild storage, alliances, guild names above characters, the history of spent points, the vote for a new master and the recall scroll. The [social phase](../stress-test.md) of the stress test plays most of it with several connections. It has not been tested with the official client yet.

## Messages

"Read" means that the layout was read completely from the client function at the given address. All numbers are little endian. "Text" is a byte string with a u16 length. "Wide text" counts UTF-16 units.

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `70F9` | Request | wide text title, wide text notice | Read. The order of the two texts is inferred from the caller | `00D3FFE0` |
| `B0F9` | Reply | `1`, or `2` and u16 error | Read | `00DBC2A0` |
| `7258` | Request | u32 amount | Read | `00D403F0` |
| `B258` | Reply | `1` and u32 amount, or `2` and u16 error | Read | `00DE4E40` |
| `70FA` | Request | u32 NPC | Read | `00D3FF20` |
| `B0FA` | Reply | `1`, or `2` and u16 error | Read | `00DBC200` |
| `7256` | Request | u32 member, text title | Read | `00D40210` |
| `B256` | Reply | `1`, u32, u32 member, text title, or `2` and u16 error | Read. The first number is skipped by the client. The server sends the guild | `00DE4590` |
| `3256` | Push | u32, text character name, text title | Read. The first number is skipped by the client | `00DE4960` |
| `7250` | Request | u32 NPC | Read | `00D4A000` |
| `B250` | Reply | `1`, or `2` and u16 error. After error `4C48` a text with a name follows | Read | `00DE5910` |
| `7252` | Request | u32 NPC | Read | `00D3C140` |
| `B252` | Reply | `2` and u16 error. The client has no success branch | Read | `00DE3190` |
| `3253` | Push | u64 gold | Read | `00DE31F0` |
| `3255` | Push | raw bytes, collected until `3254` | Read | `00DE32A0`, parsed by `00DE2540` |
| `3254` | Push | empty | Read | `00DE32D0` |
| `7251` | Request | u32 NPC | Read | `00D4A000` |
| `B251` | Reply | `1`, or `2` and u16 error | Read | `00DE6BD0` |
| `7034` op `1D` | Request | u8 from, u8 to, u16 amount, u32 NPC | Read | `008776C0` |
| `7034` op `1E`, `1F` | Request | u8 source, u8 target, u32 NPC. `1E` stores, `1F` takes out | Read | `008775F0` |
| `7034` op `20`, `21` | Request | u64 gold. `20` stores, `21` takes out | Read | `00877530` |
| `B034` op `1D` to `21` | Reply | as the request, without the NPC | Read | same functions |
| `70FB` | Request | u32 unique ID of the other master | Read | `00D3D870` |
| `B0FB` | Reply | `1`, or `2` and u16 error | Read | `00DB9850` |
| `3080` kind `6` | Push | u32 unique ID of the asking master. Answered by the shared `3080` answer | Read | `00DC2A3E` |
| `70FC` | Request | empty | Read | `00D3FE80` |
| `B0FC` | Reply | `1`, or `2` and u16 error | Read | `00DBC1A0` |
| `70FD` | Request | u32 guild | Read | `00D3FCF0` |
| `B0FD` | Reply | `1`, or `2` and u16 error | Read | `00DB97F0` |
| `3102` | Push | u32 alliance, u32 crest, u32 leading guild, u8 count, then u32 guild, text name, u8 level, text master, u32 model, u8 members | Read | `007116F0` |
| `38F5` kind `12` hex | Push | u8 1 then u32 guild leaving, u8 2 then u32 guild expelled, or u8 3 alone for breakup | Read. `00DBAD25`, `00DBAF38`, `00DBB0E4` |
| `38F5` kind `5` | Push | u8 mask. `04` u8 level, `08` u32 points, `10` wide text title and notice | Read. Other bits are not sent | `00EB5B70` |
| `38F5` kind `6` | Push | u32 member, u8 mask. `01` u8 level and u8 highest level, `02` u8 logged off, `08` u32 contribution, `80` u16 region | Read. Other bits are not sent | `00EB6400` |
| `3101` | Push | The roster now carries level, points, title and notice. After the region of a member stand two dates: the last logout and the day of the highest level. The last byte of a member is the "logged off" flag. The roster ends with u8 count and, for each open vote, u32 key, u8 kind, u32 milliseconds | Read | `00712190`, `00721230` |
| `30FF` | Push | u32 unique ID, u32 guild, text guild name, text title, u32 crest, u32 alliance, u32 alliance crest, u8 fortress role, u8 friendly | Read. An empty name is a fatal error in the client | `00DB69E0` |
| `3100` | Push | u32 unique ID | Read | `00DC64E0` |
| Spawn of a character | Push | The guild name stands before the guild ID. The text after the ID is the title of the member | Read | `00A114E0` |
| `7501` | Request | u32 NPC | Read | `00D40340` |
| `B501` | Reply | `1`, u8 count, then u64 Unix seconds, text name, u32 points, u8 kind. Or `2` and u16 error | Read. The kinds come from the text table built in `00EB2CB0` | `00DBC6D0` |
| `7105` | Request | u32 NPC | Read | `00D40160` |
| `B105` | Reply | `1`, or `2` and u16 error | Read | `00DBC320` |
| `7106` | Request | u32 key of the vote | Read | `00D49E70` |
| `B106` | Reply | `1`, u32 key, u32 milliseconds, u8 count, then u32 member, u8 votes. Or `2` and u16 error | Read. Any error except `5008` is a fatal error in the client | `00DCB110` |
| `7107` | Request | u32 NPC, u32 key, u8 place in the list of `B106` | Read | `00D49F20` |
| `B107` | Reply | `1`, or `2` and u16 error `5008` | Read | `00DCB0B0` |
| `3908` kind `1` | Push | u32 key, u8 `0` for a master vote, u32 milliseconds. A vote started. Kinds `0` and `2` are a fatal error in the client | Read | `00DCB1D0` |
| `3908` kind `3` | Push | u32 key, then `1` and u32 new master, or `2` for cancelled | Read | `00DCB1D0` |
| `3908` kind `4` | Push | u32 key, u8 old place or `FF`, u8 new place, u8 votes of the new place | Read. The client checks the number of votes | `00DCB1D0` |
| `3908` kind `5` | Push | u32 key, u32 milliseconds that remain | Read | `00DCB1D0` |
| `7030` | Push | u32 number of the recall, u32 sender, u32 seconds of the progress bar | Read. Neither number may be 0 | `00DE4D20` |
| `7025` kind `11` | Request | As every chat line. The text starts with `-guild): ` | Read | `00A758AF` |
| `B025` | Reply | `1`, or `2` and u16 error, then u8 kind and u8 index. `200B` not allied, `200E` no right | Read | `00D99CB0` |
| `3026` kind `11` | Push | text sender, UTF-8 text | Read | `00D9A3D0` |
| `7031` | Request | the two numbers of `7030`, u8 `1` for yes | Read | `00D404A0` |
| `B031` | Reply | `1`, or `2` and u16 error | Read | `00DE4C00` |

## Rules

- Each request is one database transaction behind the lock that all guild commands use. It reads rank, rights, level and points again.
- Rights are the check boxes of the client: `1` invite, `2` expel, `4` titles, `8` storage, `16` notice. The client tests `1`, `2`, `4` and `16` in `00EB7920`. That `8` means storage follows from the order of the boxes.
- **Alliance chat.** A line that starts with `%` goes to all online members of all allied guilds. The writer needs the right `4`. The same box gives titles. The client has one box for both: it is in the column "Name", and `00EA8950` counts the members who have it as "union chatting people" out of 12 (`00EA97D0`). A change that would give it to more than 12 members, the master included, is refused with `4C4B`. A guild that already has more keeps them.
- The client prints `sender(Union` and then the text, so the text itself carries the guild name. The server writes this name again. Nobody can speak for another guild, and a client that sends the bare text also works.
- After a stored change the server reads the guild again and sends each online member only what differs from the last state that client received.
- **Points.** The client asks "Will you exchange SP into GP", so the source is skill points, one to one. The points leave the player and reach the guild in one transaction. The live balance changes only after the commit, so a refusal needs no refund. Until the result is known, no save replaces the skill points or masteries of the player, and learning, skill withdrawal and a second contribution are refused. If the commit is not confirmed, the player is disconnected without writing a balance. The next login shows what the database stored. Skill points gained in that short time are kept. The save runs after the contribution and adds them once to the stored balance, whether the contribution was stored or not. This also covers a logout before the result arrives.
- **Level.** The master raises the level at the guild manager. The client tables at `0146A8B8` and `0146A8C8` give the cost.

| From level | Points | Gold | Members before the step |
| --- | --- | --- | --- |
| 1 | 5,400 | 3,000,000 | 15 |
| 2 | 50,400 | 9,000,000 | 20 |
| 3 | 135,000 | 15,000,000 | 25 |
| 4 | 378,000 | 21,000,000 | 35 |

  Level 5 is the last one and holds 50 members (table `0146BE28`). A guild that already has more members keeps them, but nobody new can join.
- **Titles.** They need the right `4` and guild level 4, as in the client. Only the master can name the master. An empty title removes it.
- **Storage.** It opens from guild level 2 with the right `8`. One member uses it at a time and holds a lease in the database. A second member is told who uses it. Each transfer checks the lease, the membership and the right in the transaction that also changes the bag, the wallet and the storage. The lease ends on closing, distance, death, leaving the guild and logout. After a crash it runs out within five minutes.
- The storage stays closed for a player in a job outfit (`4C5F`), and no outfit is put on while it is open. Trade goods cannot enter it.
- A used pet scroll never enters the storage, neither by a deposit nor by a swap. Every other item keeps its variance, level, magic options, sockets and durability.
- While a member uses the storage, that member cannot leave, be expelled or change rights, and the guild cannot be disbanded.
- A guild with items or gold in its storage cannot be disbanded. If a guild disappears because all its characters were deleted, the rows stay in `local_guild_storage` and `local_guild_storage_items`.
- These two protections also apply while the switch is off.
- **Alliances.** Both masters stand near each other. The first guild leads. Only its master can invite and expel. If the leading guild leaves, or one guild would remain, the alliance ends. An allied guild cannot be disbanded.
- **Alliance departures.** After a confirmed commit and before the roster refresh, send one `38F5` kind `12` to online members who still know the old alliance. Leave and expulsion resolve the guild name through `0070BB90` without checking for a missing entry, so skip clients missing that guild. Breakup clears the map at `00DBB149`. The server chooses breakup whenever the transaction dissolves the alliance, including when only two guilds remained. This choice needs a live comparison.

- **Live changes.** A change also reaches the online members of allied guilds, because their alliance page shows the level, the master and the size of each guild. If reading the guild fails, the server tries again after five seconds.
- **Member list.** The last logout comes from `characters.last_logout`, in UTC. A date has 6 bits for the year since 2000, 4 month, 5 day, 5 hour, 6 minute and 6 second. Month and day start at 1 (`00707F54`), as in the character list. The other date (`00708078`) marks a new highest level for a week. The server does not store that day and sends 0, so the mark appears only while the window is loaded.
- A new level of a member who is online reaches the others at once, a new region at most every three seconds. The list shows these values and not the ones of the last save.
- **Refusals.** The replies to inviting, leaving, expelling, transferring and disbanding name the reason:

| Code | When |
| --- | --- |
| `4C06` | Busy: the other player has an open invitation, or a request is still running |
| `4C12`, `4C17` | Already in the own guild, in another guild |
| `4C13` | The guild is full |
| `4C16` | The invited player declined or did not answer. The client shows nothing for the first reply, so the inviter gets a second one |
| `4C1B` | Not carried out: a database error, or disbanding with members left. The client has no text for the second case |
| `4C1D` | No such character or member. The client shows the same text as for `4C1B` |
| `4C1E` | The own right is missing |
| `4C1F` | The master cannot be expelled and cannot leave |
| `4C24` | The other member has the same or a higher rank |
| `4C25` | Not in a guild any more |
| `4C60` | Too far from the guild manager |

- **After a teleport.** The character data that the client gets then clears its guild window (`009F7AF3`, `0070E790`). The server sends the roster again as soon as the client has loaded.
- **War values.** A member row carries, in this order: ID, name, grade, level, contribution, rights, then u32 war contribution, u32 kills and u32 deaths, nickname, u32 character model, role, region and the two dates (`00712190`, `00707D10`). `B0F0` uses the same reader (`00DB89E0`). The server does not store the war values of a member and sends 0, so a roster in the middle of a war sets them back for its reader.
- **Own title.** The roster writes a title or a role above the own character only when there is one (`00DC7CB0`). When either ends, for example when an officer becomes master, the player gets `30FF` for the own character.
- **Founding.** `B0F0` only fills the guild window. The roster (`00DC7CB0`) puts the name above the own character, and it is first sent when another member joins. The founder therefore gets `30FF` for the own character right after `B0F0`.
- **Grades in the member list.** The window writes a text only for grade 0 (Master), 5 (Vice Master) and 10 (Member), read at `00EB9ACC`, `00EB9B48` and `00EB9BC2`. For any other number the line keeps the text of the member that it showed before. The server sent 1 for everybody but the master, so a member could read "Master" after the list was sorted again.
- **Names.** Every player in view sees the guild name and the title. Joining, leaving, a new title and a new alliance change it at once. A player who left or was expelled gets `3100` for the own character as well, because nothing else takes the name from above it. The server sent the name in the wrong field before, so no name was visible. While the switch is off the name stays in the wrong field, because the Rust client reads it there. The switch is on by default, so the Rust client shows the title of the member in place of the guild name until it reads the name before the ID.
  A job outfit hides guild and title from everybody. While it is worn no `30FF` or `3100` is sent for that player.
- **History.** The client text is "[name] has spent [n] GP for [kind]", so the list shows spending only and no gifts. The server records raising the level (kind `5`) and buying an item (kind `6`). The row is part of the same transaction. Spending from before this version is not listed.
- **Vote for a new master.** The rules stand in the guide of the client (`SRO_GGW_GD_MANAGEMENT`). A member starts the vote at the guild manager when the master has not been in the game for 45 days. Otherwise the answer is `4C33`. It takes 10 minutes. Candidates are the members who were in the game within 15 days. Who was in the game within three days can vote once, also after logging in later. The others read `5008`, "Voting rights suspended because you have not connected to the server for last three days". A vote can be changed. Whoever has 60 percent of the votes becomes master, so a tie elects nobody. Without a winner everything stays as it was. During the vote nobody can join, leave, be expelled or change rank or rights. The client has texts for leaving (`4C38`) and expelling (`4C39`). If the members change anyway, for example because a character was deleted, the vote is cancelled. The result is told only after it was stored. The old master becomes a plain member with no rights, as after a transfer.
- **Recall scroll.** Item `9267` costs 100,000 gold and 1,000 guild points at the guild manager. Gold, points, item and the history row are one transaction. The item table gives a reuse delay of one hour, 30 seconds of waiting and guild level 5. It works only in a town, for which the client has a text (`1903`). Every online member is asked once. Who agrees is moved to the place where the master used the scroll. Moving, fighting or damage breaks it off, as with a return scroll. A member with a transport or stored trade goods cannot agree.

## Local choices

- The 60 percent are counted from the votes that were cast, as the guide says. One vote is enough if nobody else votes.
- If the master enters the game during the vote, it is cancelled with the text about unmet requirements (`UIIT_MSG_MRELEASE_BROKEN`). The guide does not cover this case.
- Absence is counted from `characters.last_logout`. A master without that date never left the game properly and counts as present.
- If the old or the new master has the guild storage open when the vote ends, the result waits and the server tries again every five seconds. Until then neither of them can open the storage again or renew the lease, so it takes one lease of five minutes at most. Nobody hears a result before it is stored, and the other guild commands stay closed.
- A decided vote is not cancelled by a database error or by a request to delete the character of the old master. Only a winner who left the guild or is being deleted loses it.
- A running vote is kept in memory. A restart ends it without a result, and a member can start another one. A decided vote that waits for the storage is stored in `local_guild_election.winner` (migration `20261227000018_guild_election_winner.sql`). After a restart the server finishes it. A result older than one day no longer counts, for example after the switch was off.
- Only the master can buy and use the recall scroll. The item data does not say who can.
- The list of spent points shows the newest 50 rows first.
- The reuse delay of the recall scroll is kept in memory like that of other items. It ends when the player logs out.
- Besides the recall scroll the guild managers sell the crest items, see [guild-crests.md](guild-crests.md). The other goods for guild points are not sold. They serve guild mercenaries and the fortress war.
- Raising the level uses up the points. The client only shows that they are required.
- Storage has 30 slots at level 2 and 30 more for each level, up to 120. The client says that "30 slots" are added but not when.
- Guild storage has no deposit fee.
- An alliance needs guild level 2 on both sides and holds at most 8 guilds. The client has error texts for both limits but no numbers.
- A title has at most 12 letters or digits. A notice title has at most 64 units. The notice has at most 1,023, which is the size of the client window.
- Too few skill points are refused with the general text `4C1B`. The client has no text for that case. The same text answers disbanding with a filled storage.
- One account can send 5 requests in a row and then one per second.
- The clean-up, the length, the rate and the item links of the alliance chat are those of every other channel. The block list has no effect, as in the guild chat.

## Left unhandled

| ID | Purpose | What is missing |
| --- | --- | --- |
| `70F6` | Older way to give points | The writer `00D3E120` has no caller in this client. `7258` replaced it |
| `7259` | Abilities of guild soldiers | Their strength is not known, see [mercenaries.md](mercenaries.md) |

Other guild systems have pages of their own: [guild wars](guild-wars.md), [roles](guild-roles.md) and [crests](guild-crests.md).

## Known gaps

- `00EB7920` also tests the right `10000000h`, which opens the page with the rights. No box sets it and the server never sends it. The page opens for every member anyway.
- An allied guild that gains a level receives a new roster instead of the short level message, because the alliance list contains the level.
- While a vote runs, a change of the alliance reaches the members who follow the vote only at the end. A new roster would replace the vote on their screen.
- `3100` takes the guild away from a character in view. Whether the client also hides the old title at once was not seen in the code.
- If a purchase fails because the guild has too few points, the client shows the general "busy" text.
- If a recall is broken off, the progress bar of the client may still run to its end. No message to stop it was found.

## Test with the official client

Use a copy of the database.

1. Log in with a guild master and two members. Give one of them the notice right. Change the notice with both accounts, then with the third. The third must be refused. Log in again and compare.
2. Give skill points with a member. Check the skill points, the guild points and the contribution in all three guild windows. Log in again.
3. Raise the level at the guild manager, first with too little gold, then with enough. Check gold, points and level for everyone.
4. At level 4, give a title to a member. Remove it again.
5. Open the storage with one member and try it with a second. The second must see the name of the first. Move, split, store and take out items and gold. Close it and open it with the second member.
6. Close the client while the storage is open. Another member must be able to open it, at the latest after five minutes.
7. Try to disband the guild with an item in the storage.
8. Form an alliance with a second guild. Decline once and let the prompt expire once. Then accept, look at the alliance page, add a third guild and keep all three alliance windows open. Let the third guild leave, invite it back and expel it. Check the named notice and roster on all sides each time. Let the leader leave and check that the remaining windows clear immediately. Check again after reconnecting.
9. Watch the member list while members log in and out.
10. Stand next to a member of another guild and a player without a guild. All must see the guild name and the title. Invite the player, change a title, expel the player. The names must change without a new login.
11. Raise the level of an allied guild and look at the alliance page of the other guild.
12. Look at the history at the guild manager after raising the level and after buying a recall scroll.
13. Try to start a vote while the master is in the game: the client says that elections cannot be called during this period. Log the master out, set its `last_logout` back by 45 days and start a vote with three other members. Let one log in only after the start. Vote, change a vote and wait 10 minutes. Try to leave during the vote. Repeat it and log the master in during the vote: it must end without a result.
14. At guild level 5, use the recall scroll outside a town, then in a town. Let one member agree, one decline and one agree and walk away.
15. Form an alliance. Give the right in the column "Name" to one member. Write `%hello` with the master, with this member and with one who has no right. Both guilds must see the first two lines with the right guild name. The third writer must read that the authority is missing. Write it once without an alliance.
