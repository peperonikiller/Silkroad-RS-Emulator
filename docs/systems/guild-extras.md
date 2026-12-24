# Guild extras

Switch: `guild-extras` under `[game.systems]`. While it is off, the requests on this page are ignored without a reply and rosters look as before.

It adds the guild notice, guild points, guild levels, member titles, guild storage and alliances. It has not been tested with the official client or against a database yet.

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
| `38F5` kind `5` | Push | u8 mask. `04` u8 level, `08` u32 points, `10` wide text title and notice | Read. Other bits are not sent | `00EB5B70` |
| `38F5` kind `6` | Push | u32 member, u8 mask. `02` u8 logged off, `08` u32 contribution | Read. Other bits are not sent | `00EB6400` |
| `3101` | Push | The roster now carries level, points, title and notice. The last byte of a member is the "logged off" flag | Read | `00712190` |

## Rules

- Each request is one database transaction behind the lock that all guild commands use. It reads rank, rights, level and points again.
- Rights are the check boxes of the client: `1` invite, `2` expel, `4` titles, `8` storage, `16` notice. The client tests `1`, `2`, `4` and `16` in `00EB7920`. That `8` means storage follows from the order of the boxes.
- After a stored change the server reads the guild again and sends each online member only what differs from the last state that client received.
- **Points.** The client asks "Will you exchange SP into GP", so the source is skill points, one to one. The skill points leave the player at once. A refusal returns them, also after a logout. If the database does not confirm the commit, the player is disconnected and nothing is returned, because that could double them.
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
- A used pet scroll never enters the storage, neither by a deposit nor by a swap. Every other item keeps its variance, level, magic options, sockets and durability.
- While a member uses the storage, that member cannot leave, be expelled or change rights, and the guild cannot be disbanded.
- A guild with items or gold in its storage cannot be disbanded. If a guild disappears because all its characters were deleted, the rows stay in `local_guild_storage` and `local_guild_storage_items`.
- These two protections also apply while the switch is off.
- **Alliances.** Both masters stand near each other. The first guild leads. Only its master can invite and expel. If the leading guild leaves, or one guild would remain, the alliance ends. An allied guild cannot be disbanded.

## Local choices

- Raising the level uses up the points. The client only shows that they are required.
- Storage has 30 slots at level 2 and 30 more for each level, up to 120. The client says that "30 slots" are added but not when.
- Guild storage has no deposit fee.
- An alliance needs guild level 2 on both sides and holds at most 8 guilds. The client has error texts for both limits but no numbers.
- A title has at most 12 letters or digits. A notice title has at most 64 units. The notice has at most 1,023, which is the size of the client window.
- Too few skill points are refused with the general text `4C1B`. The client has no text for that case. The same text answers disbanding with a filled storage.
- One account can send 5 requests in a row and then one per second.

## Left unhandled

| ID | Purpose | What is missing |
| --- | --- | --- |
| `70F6` | Older way to give points | The writer `00D3E120` has no caller in this client. `7258` replaced it |
| `7031`, `7030` | Recall of members | The meaning of the numbers and the item or skill that starts it |
| `7105`, `7106`, `7107`, `3908` | Vote for a new master | `3908` was read only in part. The end of a vote and its duration are unknown |
| `70FF` | Fortress roles | Needs the fortress war |
| `7110`, `7112`, `7113`, `7114` | Guild war | The layouts are known, but a war only has a purpose with fights between guilds. PvP stays limited to free PvP |
| `7501` | History of guild points | The meaning of the kind byte in each row of `B501` |
| `7259` | Reset of mercenary abilities | There are no guild mercenaries |
| `347F`, `74F8` | Guild crest | The client uploads the picture to a separate file server and loads it from there. That needs such a host and its address |
| Union chat | Right `10000000h` | Not part of the requests on this page |

## Known gaps

- A member sees changes in allied guilds, such as a new level or member count, only after the next full roster.
- An allied guild that gains a level receives a new roster instead of the short level message, because the alliance list contains the level.
- The guild name above other characters is still not sent.

## Test with the official client

Use a copy of the database. Turn the switch on and restart the agent.

1. Log in with a guild master and two members. Give one of them the notice right. Change the notice with both accounts, then with the third. The third must be refused. Log in again and compare.
2. Give skill points with a member. Check the skill points, the guild points and the contribution in all three guild windows. Log in again.
3. Raise the level at the guild manager, first with too little gold, then with enough. Check gold, points and level for everyone.
4. At level 4, give a title to a member. Remove it again.
5. Open the storage with one member and try it with a second. The second must see the name of the first. Move, split, store and take out items and gold. Close it and open it with the second member.
6. Close the client while the storage is open. Another member must be able to open it, at the latest after five minutes.
7. Try to disband the guild with an item in the storage.
8. Form an alliance with a second guild. Decline once and let the prompt expire once. Then accept, look at the alliance page, leave it and expel a guild.
9. Watch the member list while members log in and out.
