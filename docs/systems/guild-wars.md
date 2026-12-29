# Guild wars

Switch: `guild-wars` under `[game.systems]`, on by default. It needs the switch `guild-extras` to show the other members of a guild. While it is off, its requests are ignored without a reply and nobody fights. Migrations `20261229000013_guild_war.sql`, `20261229000028_owner_rules.sql` and `20261231240000_guild_war_members.sql`.

One guild master declares a war, the master of the other guild agrees, and then the members of both guilds may fight each other. The [social phase](../stress-test.md) plays a war from the declaration to the end with four connections. A war between two guilds was played with the official client: question, refusal, acceptance, a kill and the figures after a new sign-in.

## Messages

"Read" means that the layout was read completely from the client function at the given address. Numbers are little endian. "Text" is a byte string with a u16 length.

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `7110` | Request | text guild name, u8 always 0, u32 period, u8 victory, u32 gold | Read | `00D3DCD0`, fields `00D3B4F0` |
| `B110` | Reply | `1`, or `2` and u16 error | Read | `00DB8EE0` |
| `3080` kind `0A` | Push | u8 kind, u32 unique ID of the asking master, text name of the asking guild, then the last four fields of `7110`. Answered by the shared `3080` answer | Read | `00DC26D8`, `00DB8FC0`, `00DB5C70` |
| `7112` | Request | u32 war | Read. The client asks "propose to end the war" | `00D3DB30` |
| `B112` | Reply | `1`, or `2` and u16 error | Read | `00DB8F60` |
| `7113` | Request | u32 NPC | Read | `00D40580` |
| `B113` | Reply | `1`, or `2` and u16 error | Read | `00DBC990` |
| `7114` | Request | u32 NPC | Read | `00D40630` |
| `B114` | Reply | `1` and u32 gold, or `2` and u16 error | Read. Error `4C45` shows "no refundable rewards" | `00DBC9F0` |
| `3109` | Push | u8 count, then for each war the war block and text name of the other guild | Read | `00DC81B0`, `007129F0` |
| `38F5` kind `19` | Push | war block, text name of the other guild. A war started | Read. Asserts that both scores are 0 | `00DBB1AC`, `00EAD380` |
| `38F5` kind `1A`, `1B` | Push | u32 war. It ends in one minute. The server sends `1A` | Read. Both share one handler | `00DBBACA` |
| `38F5` kind `1C` | Push | u32 war, u32 winning guild | Read | `00DBB83F` |
| `38F5` kind `1D` | Push | u8 `1` own guild scored or `2` the other one, u32 war, u32 points of this kill, u32 own member, text name of the other person | Read. The own member is the killer for `1` and the victim for `2` | `00DBBCB6`, `00EACBF0` |
| `38F5` kind `1F` | Push | u32 war, u32 remaining seconds | Read. Not sent | `00DBBF21` |
| `38F5` kind `23` | Push | u32 guild, text new name of a guild at war with this one | Read | `00DBBFAB` |
| `38F5` kind `32` | Push | u8 `0` refused or `2` no answer, text guild name | Read. Value `3` is not sent | `00DBB34C` |

`7111` does not exist in this client. The answer to a declaration is the shared `3080` answer.

**War block** (`006F8280`): u32 war, u32 remaining seconds, u8 victory, u32 gold, u32 first guild, u32 second guild, u32 points of the first, u32 points of the second. `7FFFFFFF` seconds is a war without an end (`00EAF5C8`). The server does not send it.

**Period** (`00C3B4D0`, `00C3B5D0`): days in bits 10 to 14, hours in bits 15 to 19, minutes in bits 20 to 25. `7FFFFFFF` means unlimited.

**Victory** (table `0146BE40`): 0 no limit, then 5,000, 10,000, 50,000, 100,000, 150,000, 250,000 and 300,000 points.

A new roster removes every war from the client (`0070E790`), and `3109` asserts that none is known. The server therefore sends `3109` once after each roster and never at another time. It remembers which wars each client knows and sends no other war message about an unknown war.

## Where to declare

In the guild window, second tab (alliance), second page (hostile guilds). Button `34` opens the declaration (`00EBDA30`) and button `35` proposes the end. The client enables the first one only for the master of the guild (`00EBEB60`), and it compares names, so no menu entry or bit of the guild manager is needed. The manager only has the entries for the compensation (`7113`, `7114`). Read, not yet pressed in the official client.

## Rules

- Only a guild master can declare, agree and give up. The rank of both is checked again in the transaction that starts the war.
- The other master must be online and able to answer, without another open question. After 30 seconds the question counts as not answered.
- The client gets no message when a question expires, so an old dialog may stay open. Its answer names no question and could agree to a war by mistake. So a master gets no war question for 60 seconds after any question of the party, union party, academy, guild, exchange, revival or war ended without an answer. That the dialog stays open is suspected, not seen.
- A guild cannot be at war with an ally or twice with the same guild. Two guilds at war cannot form an alliance.
- **Fights.** While the war runs, the members of the two guilds can hurt each other outside towns without free PvP. All of this goes through `hostile_action_allowed`. Nobody loses items or EXP. A member in a job outfit does not take part, because the outfit hides the guild.
- **Score.** A kill gives points to the guild of the killer. All members with a roster see it. The score is written to the database in the background.
- **Figures of a member.** The guild window shows the war contribution, kills and deaths of each member. A kill adds its points and one kill to the killer and one death to the victim. The client does the same by itself (`00EACBF0`) and never sets the numbers back, neither when a war starts (`00EAD380`) nor when it ends (`00EAD610`). The server stores them for each war and sends the sum over all wars of the present guild with the roster. Whoever changes the guild starts at 0 there. The figures go on after a restart. Kills from before the migration are not known.
- **End.** A war ends when a guild reaches the agreed points, when the time is over, or one minute after a master gives up. The higher score wins when the time is over. Whoever gives up loses.
- **30 days at the most.** The owner decided this. The client also offers an unlimited war and up to 30 days, 23 hours and 50 minutes. The server shortens both to 30 days and tells both masters in a notice when the question opens. The guild window shows the remaining time. The end is stored with the war, so it also holds after a restart and for the time the server was off. A war that ran out meanwhile is closed at the start, before anybody can fight.
- A guild at war cannot be disbanded (`4C46`) or renamed (`8413`).
- The war goes on when the master changes or leaves the world. It belongs to the guild. If a guild disappears because all its characters were deleted, the other guild wins within a minute.
- Members who were offline get the war with the roster at their next login. The result of a war that ended meanwhile is not shown to them.
- Open wars are read again after a restart. The time goes on while the server is off.

| Error | When |
| --- | --- |
| `4C06` | The other master has another question open, left one unanswered in the last 60 seconds or is loading, too many attempts, or the stored wars are not read yet |
| `4C1B` | The terms are not possible or gold is at stake, or the declaration failed |
| `4C1E` | Not the guild master |
| `4C25` | No member of a guild with this name is online |
| `4C3A` | These guilds are at war already |
| `4C3B` | The other guild master is not online |
| `4C3E`, `4C3F` | Too many wars of the own or the other guild |
| `4C41` | The other guild is an ally |

## Local choices

- **No gold is at stake.** The client can offer up to 500,000,000 gold as compensation. The server accepts only 0 and explains it in a notice line. So `7114` always answers "no refundable rewards" and `7113` is always refused.
- A kill is worth 10 points for each level of the victim. The client shows the number that the server sends and has no rule of its own.
- A guild has at most three wars. The client has texts for a limit but no number.
- An account can declare three times in a row and then once in five seconds.
- A draw has the winner 0. The client then tells both guilds that they lost, because it has no text for a draw.
- Giving up is not stored. After a restart in that minute the war goes on and the master can give up again.

## Unknown

- What the peace proposal of `7112` did on the original server. The client has no question for the other master, so the server ends the war without asking.
- Who paid the compensation, when, and what `7113` returned.
- The first byte of the terms. The client always writes 0 (`00C3CB96`), and any other value is refused.
- The window for the name takes 2 to 12 characters (`00C3C274`), and new guilds need such a name. A guild from before with up to 16 characters keeps its name, but nobody can declare war on it.

## Test with the official client

Use a copy of the database and two guilds.

1. Open the guild window, second tab, second page. Declare a war as the master with a compensation of 1 gold. It must be refused with a notice. Declare it again with 0 gold, ten minutes and 5,000 points.
2. Refuse once with the other master. Let the question expire once. Then agree. Both guilds must see the war in the guild window, with the right time.
3. Attack a member of the other guild outside a town. It must work without free PvP. Try it in a town and between two members of the same guild. Both must fail.
4. Kill a member. Compare the score in both guilds, and the items and EXP of the victim.
5. Teleport and log in again during the war. The guild window must still show the war and the score.
6. Try to disband and to rename the guild, and to form an alliance with the other guild.
7. Wait until the time is over. Both guilds must see the result, and attacks must stop.
8. Start another war and give up. Ask for the compensation at the guild manager.
9. Declare an unlimited war. Both masters must see the notice about 30 days, and the guild window must show 30 days.
