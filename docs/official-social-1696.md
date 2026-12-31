# Player visibility and social features in 1.696

## Status

The local game agent now serves Friends, party leadership changes, emotes, and cancellation of the logout countdown. The standard and NVIDIA Rust clients include the corresponding player and community changes. The official executable was inspected read-only. The server still has unfinished systems. F10 is reserved for the final walkthrough.

## Evidence and limits

The inspected file was `Local-Client/sro_client.exe`, SHA-256 `52118aaf075877851483d400b6b2905943e47b97b971d85b6cf59c3032c32d34`. REA inventoried the executable resources. Its evidence is in `target/social-rea-evidence.json` under record `ev_cc6bd2e1b2a20531317a71ab227660e085b0851447806fbf707f83357824f535`. The integrated analysis timed out. Focused read-only Ghidra headless runs on that same executable supplied the code evidence. Addresses below are virtual addresses for this build. The corresponding logs are in the Rust client's `target/day-ghidra` directory.

The [request inventory](official-request-review.md) found 181 distinct request IDs across 438 constant call sites. Of these, 68 matched type names in the input router and 113 need manual review. This counts references only. Shared opcodes, variable request IDs and custom routes need separate inspection. Regenerate the inventory from the emulator directory with `python tools/official_requests.py ../Local-Client/sro_client.exe`.

## Findings and changes

| Area | Observed in 1.696 | Implementation and limits |
|---|---|---|
| Friends list | FriendsRead at 00711F30 reads a byte count of groups, each with a 16-bit ID and UTF-16 name. A second byte counts friends. The player name uses a narrow string. | Fixed the old one-byte group-name encoding. 3305 loads actual accepted relationships from PostgreSQL, with the player's own categories and current presence. |
| Invitations | FriendWire at 00D47390 sends 7302 with a name. FriendsRead at 00DC5390 reads the opposite direction as two 32-bit values and a name. FriendWire at 00D47290 returns both values and a decision in 3303. 00DC5060 reads B302, including the 640B refusal branch. | The agent issues a request number and sender ID. Only the intended online recipient can accept a matching pending request. Both rows commit together. Decline uses kind 0. Timeout or departure uses kind 2 to close the outstanding dialog. |
| Reasons | 00CDA1F2 has texts for 6408 to 640F only. | 6408 own list full, 6409 already friends, 640A no answer after 30 seconds, 640B refused, 640D unknown or not online, 640E a question is already open, 640F the other list is full. When the time is over the invited player gets 640B with kind 2, which closes the question (00DC52B8). The groups keep 6418 to 641D. |
| Changes and presence | FriendsRead at 00DBE520 handles 3B07 subtypes 2, 3 and 4. Presence 0 means connected and 1 means disconnected. FriendWire at 00D3FAE0 and 00DBE470 handles 7304 and B304. | Add and remove reach both sessions. Relog sends a fresh list. An area change within the same session does not announce a logout. All messages of the friends system use the Community window (0088B440), which does not exist on a loading screen, and the client crashes without it. The server keeps them, in order, until the map change is over. |
| Groups | FriendWire at 00D474E0, 00D3FC40 and 00D3C220 writes 7310, 7311 and 7312. 00DBDB20, 00DBE400 and 00DBDD90 read B310, B311 and B312. | Added create, delete and move. Unknown and foreign group IDs are rejected. Deleting a group leaves its friends unfiled. The Rust Community window opens with U. Select a friend and choose Move here next to a group. Confirm deletion with a second click. |
| Party | SocialState at 00F38080 and 00F38AF0 uses the selected member for appointment. SocialWire at 00F38EC0 sends 706E. 00DBEEB0 reads a result and a 16-bit value on both B06E branches. AppearanceWire at 00DBFC00 handles party updates. | The current leader may appoint a different member. 3864 subtype 9 updates the party. Roster refresh includes guild and mastery changes. Auto-share pools damage before the existing XP floor and rounding. The existing bonus formula remains a local rule. |
| Nearby players and emotes | ClientRequests at 0087A5D0 writes a 3091 action byte. SocialWire at 00DD9C30 reads actor ID and action. | Rust now decodes other players, equips and animates independent models, tracks motion and removal, and shows names and radar markers. The agent derives the actor from the connection and only broadcasts to the sender and visible observers. The seven Rust commands are /greeting, /pokun, /rush, /joy, /no, /yes and /laugh. |
| Appearance | ClientRequests at 008807C0 and SocialState at 008311D0 toggle a 7402 flag. SocialWire at 00DCC580 reads B402. SocialState at 00A12AA0 consumes bits 0, 1 and 4. | The agent filters flags to 0x13 and replays session state to newly visible clients. The visual meaning of each combination still needs a native screen check. |
| Guide flags | SocialWire at 00D47F90 and 00DC6410 covers 70EA and B0EA. SocialState at 008FAD60 and AppearanceWire at 01138700 show flag operations. | The agent merges the 64-bit flags per character, owner and shard and restores them at join and recovery. Mapping them to spawn field unknown_18 is inferred from the existing mask. The native guide display still needs verification. See [migration](../migrations/20261221000001_character_guide.sql). |
| Exit | SessionWire at 00D3D0E0 sends empty 7006. 00D95E10 reads B006. ExitDialog at 0085B170 and 0086B580 handles countdown state. | The server processes exit and cancellation in receive order, including when both arrive in the same tick. Normal logout still works afterward. |

Local policy choices include a 30-second invitation timeout, a 50-friend limit matching the Rust window, 10 custom groups, 16 UTF-16 code units per group name and a 500 ms emote interval. These are not verified live iSRO limits. Group IDs currently use the database sequence within the client's signed 16-bit range. A large deployment would need per-owner ID allocation before exhausting it.

## Verification on the local server

These checks used local Rust sessions and a temporary packet test harness. The game UI in the official executable was not driven for this pass. Logs and the screenshot are in the Rust client's `target` directory unless noted.

- `nearby-live.png`, `observer.log` and `peer-live.out` show the NVIDIA client rendering another connected character and the observer receiving Pep's arrival and departure.
- `social-live.log` confirms emotes in both directions, an invitation, both party snapshots, denial of a nonleader, two transfers and disbanding.
- `friends-live.log` confirms a decline, acceptance, group creation and assignment, sign-out and sign-in notifications, the saved category after reconnecting, deletion of the group, and removal from both lists.
- `cancel-live.log` confirms that disconnecting the sender returned cancellation kind 2 with the correct name. The Rust UI test checks that cancellation closes only the matching prompt. The local database had zero friends and zero groups both before and after testing.
- `exit-live.log` confirms the session remained usable after the original logout deadline. The agent answered the empty seller list, a previously seen guide flag and an appearance change, then logged out normally.
- The agent, persistence and protocol test run passed 120 tests. Six additional PostgreSQL tests passed in isolation, including guide flags and friendships. See the emulator's `target/cancel-tests.log` and `target/social-db-suite.log`. The protocol suite also passed all 61 tests on its own with the agent's `v657` feature. A standalone build without a protocol version fails on existing version-specific spawn fields.
- All 164 Rust client tests in `target/cancel-tests.log` passed. The separate login-only roster handoff test was filtered out. Both client builds were rebuilt and the two NVIDIA launch paths were checked against the optimized executable by file hash.

## Remaining work

1. In a mixed official and Rust session, confirm the native Friends dialog, group text and status updates in both directions. Check the native leader button, guide state after login, and outfit flags. Test battle-arena restrictions separately. The agent currently uses a generic failure for some invalid requests.
2. Implement persistent server-side block lists. FriendWire at 00D3CB10 and 00DF8BF0 shows 730D and B30D with separate list and add/remove fields, covering mail, whispers and party matching. The initial sync and enforcement paths need confirmation. Rust still has local filters.
3. Implement trading and seller workflows with item and gold consistency checks. 3537 currently records the trade preference only. The 750E request returns a valid empty seller list because there is no seller store yet. SocialWire at 00E02DB0 reads status and a one-byte count. ClientRequests at 00D45DE0 writes two strings for 70B1. The merchant-stall lifecycle and academy registration remain open.
4. Continue the request inventory review and leave the F10 Item Mall for the user's walkthrough last.
