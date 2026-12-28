# Character-specific GM sessions and 1.696 name rules

Staff accounts retain the existing role policy. An ordinary account only receives the character_gm command list when it owns a live character marked gm with a literal [GM] prefix on that server. Selection applies those grants to a copy of the world session after the database lookup checks ownership. The account remains a player. Ordinary slots, website roles, name strings and client claims cannot grant command permission on their own. To revoke privileges, close the active staff session, clear the character flag and review any independent account role.

Apply the character_gm migration before using this branch. The default ten requests are FindUser (1), GoTown (2), WorldStatus (4), LoadMonster (6), MakeItem (7), MoveToUser (8), Invisible (14), Invincible (15), MobKill (20) and ping (72). IDs are decimal. All other requests are denied. Limit per account is a burst of six, then one per second. Client-only graphics and camera settings are not world updates.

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
| 13 | Ban, bansel | name (`00A8EB10`, `00A8E840`) | Built, not granted. Disconnects. It does not lock the account |
| 14, 15 | Invisible, Invincible | none | Granted |
| 16 | PosTo, WP | u16 region, 3 f32, u16 world (`00A94E70`, `00A95200`) | Built, not granted. Outdoors only |
| 17 | RecallUser | name, and optionally the place of 16 (`00A9B8C0`) | Built, not granted |
| 18 | RecallGuild | name (`00A9B6F0`) | Built, not granted |
| 20 | MobKill | u32 object, u8 (`00A98790`) | Granted |
| 31 | MoveToNPC | code (text) | Built, not granted |
| 72 | ping | none | Granted |

Every use, also a refused one, is written to the log of staff commands. Nobody is moved while dead, on a loading screen, in an arena, with a transport or in a trade. A job suit only allows the way to town.

To let game masters use one of the new commands, add a row, for example for RecallUser:

```sql
INSERT INTO game_role_command_grants (role, command_id) VALUES ('character_gm', 17);
```

### Refused, and why

| ID | Name | Reason |
| ---: | --- | --- |
| 10 | SetTime (u8) | Time of day is the same for everybody and follows the server clock |
| 12 | Zoe (u32, u8, u8) | Creates monsters in numbers. LoadMonster does it with the limits of this server |
| 19, 48 | Instance (u16, u16), FlagWorld (u8) | World numbers of the former server |
| 23, 24 | BlockLogout (name, u8), AllowLogout (name) | Meaning of the u8 not known |
| 25 | LieName (name) | Wrong names in front of players |
| 26 | fatigue (name) | No such system here |
| 27 to 30 | InitQ, ResetQ, CompQ, RemoveQ (quest code) | A finished quest pays its reward |
| 32, 50, 55 | Siege, barena, triggeraction | Start events by hand. The server has its own schedule |
| 35, 78 | makerentitem (code, u8), randombox (u32, u32) | Give items |
| 42, 43 | SpawnUnique_Loc, SpawnUnique_All | Unique monsters have their own places and times |
| 49 | ClearInven | Destroys items without a way back |
| 57, 64 | prison (name, u32), release (name) | No prison: place and unit of the time are not known. The block of an account belongs to the website |
| 56, 65 to 71, 74 to 77 | checksromacrouser, rotime, entergmm, allreturn, pet2, reset_optlv, reset_cooltime, endofvip, vipclass, CellServerCheck, changevip | Tests, or systems that this server does not have. allreturn would move everybody at once |
