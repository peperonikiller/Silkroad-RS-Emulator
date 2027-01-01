# Character-specific GM sessions and 1.696 name rules

Staff accounts retain the existing role policy. An ordinary account only receives the character_gm command list when it owns a live character marked gm with a literal [GM] prefix on that server. Selection applies those grants to a copy of the world session after the database lookup checks ownership. The account remains a player. Ordinary slots, website roles, name strings and client claims cannot grant command permission on their own. To revoke privileges, close the active staff session, clear the character flag and review any independent account role.

Apply the character_gm migration before using this branch. The default ten requests are FindUser (1), GoTown (2), WorldStatus (4), LoadMonster (6), MakeItem (7), MoveToUser (8), Invisible (14), Invincible (15), MobKill (20) and ping (72). IDs are decimal. Other commands need their own grants or the developer role. Limit per account is a burst of six, then one per second. Client-only graphics and camera settings are not world updates.

The 1.696 command registry maps MobKill to 00A98790. It sends 7010 subcommand 0014, a selected entity ID and a byte from 0 through 100 or 255. The local implementation only removes visible GM-summoned monsters belonging to that player, without drops or credit. The numeric argument is accepted for compatibility. The client sends enhancement or stack count in the last byte of MakeItem (00A97E20). Local enhancement limit is +15. Commands moving the GM are limited to enabled overworld regions and exclude recovery, death and job activity. Local diagnostic replies use B010 text. The nameplate code at 009E2123 compares four wide characters to [GM] and selects FFFFD87A on match.

The name validator loads the international Latin entries from the 1.696 abusefilter.txt file in Media.pk2 at startup. The six-column group beginning at index 24 was chosen for the Latin rules in this pack. Exact versus fragment matching, handling of short terms and common digit substitutions are local policy. The same validator covers availability checks, creation and character or alias rename requests. Existing names are untouched. If the table is missing, the agent warns and uses the built-in rules.

Run the ignored character_staff integration test on an isolated database with a flagged GM and ordinary sibling. Also run the official_latin_name_rules and crest_and_item_are_stored_together tests with local Media.pk2 and a disposable PostgreSQL instance. Confirm console activation, gold name color, world movement, staff visibility and crest display with two official windows before claiming live client parity.

## Commands of the client

`7010` is a u16 command and its values. The client has a table of names (`gm.txt` was read from the handlers below). A text is a u16 length and the bytes. "Granted" means that the role `character_gm` has it. Developers have every command that the server knows.

| ID | Name in the client | Values | Server |
| ---: | --- | --- | --- |
| 1 | FindUser | name (`00A94290`) | Granted |
| 2 | GoTown | none (`00A95110`) | Granted |
| 3 | ToTown | name (`00AA4010`) | Built, not granted. Sends a player to their return point |
| 4 | WorldStatus | none | Granted |
| 5 | Stat | name (`00AA19C0`) | Built, not granted. Tells level, HP, place and state |
| 6, 7, 8 | LoadMonster, MakeItem, MoveToUser | see above | Granted |
| 10 | SetTime | u8 hour | Opt-in. Sets the agent sky to 00–23 on the hour and broadcasts 3027. Keeps advancing until restart. No change to event schedules |
| 12 | Zoe | u32 monster, u8 count, u8 rarity | Opt-in. Uses LoadMonster rules and the 1–32 limit |
| 13 | Ban, bansel | name (`00A8EB10`, `00A8E840`) | Built, not granted. Disconnects. It does not lock the account |
| 14, 15 | Invisible, Invincible | none | Granted |
| 16 | PosTo, WP | u16 region, 3 f32, u16 world (`00A94E70`, `00A95200`) | Built, not granted. Outdoors only |
| 17 | RecallUser | name, and optionally the place of 16 (`00A9B8C0`) | Built, not granted |
| 18 | RecallGuild | name (`00A9B6F0`) | Built, not granted |
| 20 | MobKill | u32 object, u8 (`00A98790`) | Granted |
| 23, 24 | BlockLogout, AllowLogout | name, plus u8 for BlockLogout | Opt-in. Timed hold on another player's voluntary logout or restart. AllowLogout releases the hold |
| 27, 29, 30 | InitQ, CompQ, RemoveQ | quest code, 1–128 bytes | Opt-in. Acts on the sender's own quest log. See restrictions below |
| 28 | ResetQ | none on 1.711, or one length-prefixed quest code for compatibility | Opt-in. Resets eligible active hunts in the sender's journal |
| 31 | MoveToNPC | code (text) | Built, not granted |
| 43 | SpawnUnique_All | none | Opt-in. Accelerates configured timers, keeping the normal places and live monster checks. At most once per 15 seconds per agent |
| 67 | allreturn | none | Opt-in. Queues eligible outdoor players on this agent for their individual towns. At most once per minute after a successful request |
| 71 | reset_cooltime | none | Opt-in. Clears only the caller's server skill cooldowns and cast delay. Preserves swings, items and alchemy |
| 72 | ping | none | Granted |

Apply `20270101000100_gm_controls.sql` before assigning the additional IDs. This extends the grant constraint without adding role rows. Restart the agent for the handler changes and reconnect after role changes. The command history writer also needs the portal history table. A missing table prevents durable audit entries.

GoTown and MoveToUser use the same loading screen and world reset as other staff movement. PosTo and explicit RecallUser support world 1 only. Nobody is moved while dead, on a loading screen, in an arena, with a transport or in a trade. Both Stat and movement check the equipped outfit. A job record alone does not restrict travel. While wearing a job suit, a player can only be moved to their own town.

The duration byte of BlockLogout is interpreted locally as 1–255 real seconds. It cannot block a lost connection or override an exit already underway. The client sees its existing combat logout error during the hold.

InitQ checks eligibility. CompQ requires completed objectives and uses the existing inventory and reward transaction. Special dialogues, paid bag expansions, jobs and selection rewards still require the NPC. RemoveQ follows abandonment rules. These commands report queuing separately from the save result.

Use `/resetq` without arguments on the official 1.711 client. The server resets all eligible active hunts on the issuing character, including hunts ready to turn in. Each returns to hunting with zero objective counts. Completed quests, prior completions, daily lockouts, pending rewards, timed quests and quests involving items or special objectives are preserved. The console reports the number queued and a separate save result for each hunt. A client that sends a quest code resets only that hunt.

Local policy covers timing, quest restrictions, the meaning of Zoe, and the effects of the world commands. Client request IDs alone do not establish official server behavior.

To let game masters use one of the new commands, add a row, for example for RecallUser:

```sql
INSERT INTO game_role_command_grants (role, command_id) VALUES ('character_gm', 17);
```

### Refused, and why

| ID | Name | Reason |
| ---: | --- | --- |
| 19, 48 | Instance (u16, u16), FlagWorld (u8) | World numbers of the former server |
| 25 | LieName (name) | Wrong names in front of players |
| 26 | fatigue (name) | No such system here |
| 32, 50, 55 | Siege, barena, triggeraction | Start events by hand. The server has its own schedule |
| 35, 78 | makerentitem (code, u8), randombox (u32, u32) | Give items |
| 42 | SpawnUnique_Loc | Still need a verified location request and arguments |
| 49 | ClearInven | Destroys items without a way back |
| 57, 64 | prison (name, u32), release (name) | No prison: place and unit of the time are not known. The block of an account belongs to the website |
| 56, 65–66, 68–70, 74–77 | checksromacrouser, rotime, entergmm, pet2, reset_optlv, endofvip, vipclass, CellServerCheck, changevip | Unconfirmed semantics or missing game systems |

## Rust client effective role

The official 1.696 snapshot retains its existing console bit and layout. A Rust client can send 0x7F74 with a single version byte (1) after entering the world. That connection alone receives 0xBF74 containing the version byte, its own little-endian u32 world UID and a role byte. Player is 0, GM 1, EM 2, GA 3 and Developer 4. A character-only GM reports GM even when the account role is player. The query has no target or privilege input. Unsupported versions and requests outside the world receive no reply.

The Rust staff UI requires the console bit and a matching GM, EM or GA reply. Command grants remain server-side. A role response grants no command rights. Reconnect after changing roles.
