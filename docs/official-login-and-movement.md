# Local 1.696 login and movement checks

## Login

The December 20 22:26:42 and December 21 00:50:29 local client dumps both show an access violation reading null at 0x0072E1B1. They share the same game startup stack through 0x00FE8F20, 0x007D6280 and 0x00905240. The row identifiers at the same caller frame differ (0x4C61 and 0x57FA). No single bad character, item, fortress record or packet has been established as the cause.

REA identified the local x86 executable with SHA-256 `52118aaf075877851483d400b6b2905943e47b97b971d85b6cf59c3032c32d34`. Its deep analysis timed out. The focused headless Ghidra output is in the Rust client's `target/day-ghidra` directory, especially LoadingPath, RosterCrash, MotionInput, RequestCallers, MentorPage, StateChange and PaceMode. The executable and PK2 files were left unchanged.

The two login requests preceded the crashes by about a second. They reached the gateway 10.641 and 9.663 seconds after the TCP ping list request. Separate successful sessions logged in at 4.788 and 19.913 seconds. This is a small sample and loading time remains a hypothesis.

The gateway now waits until 20 seconds after the first 0x6107 before reserving the agent slot for sessions authenticated between one and twenty seconds. Subsecond sessions keep the fast path. This timing heuristic can also delay a slow Rust login. Repeated pings do not extend the deadline. The current session's logs are in `logs/gateway-handoff.log` and `logs/agent-motion.err` under the workspace root. The first three roster checks are in `logs/agent-handoff.err`. Run `python tools/login_trace.py` from the emulator directory for a local timestamp summary, including any new client dump.

The opt-in Rust test `session::local_roster_handoff` uses the existing local login and stops before world entry. With the account offline, set `SRO_ROSTER_TEST_PAUSE_MS` to 9663, 10641 or 0 and run `cargo test --locked --offline --bin silkroad-rust-client local_roster_handoff -- --ignored --nocapture` in the Rust client directory. Each timing returned three characters on the live server. This test exercises the server, not the native loading code.

For native verification, use Play Local Silkroad and sign in at normal speed. Repeat on fresh launches, including one login around ten seconds after the server list appears. Confirm character selection and entry into the world. Check the timeline for any new exception. A crash before the gateway handoff would be evidence against the timing workaround.

## Full servers and optional login code

After password and any secondary code checks, the gateway reserves a place with the game agent. Only a full response starts a visible queue. Both listeners in the same gateway process share one line per shard. Each line accepts up to 4,096 accounts. The first player retries once per second and a departure wakes the next player. Keepalives maintain the connection. Canceling, disconnecting or going silent for five minutes releases the place. A gateway restart clears the line.

The local Global 1.696 login reader at 00585E00 handles A10A error 1A with the queue total and milliseconds per place. The 210E reader at 005866B0 also takes a position with status 1. The client multiplies the estimate by position at 00BC755A. Rusty starts at 30 seconds per place and smooths observed admission intervals. These timing and queue limits are local choices. Action 1 on 610F cancels with A10F acknowledgment. The optional action 2 browser service is unavailable. Admission uses the normal A10A success.

Under Account settings, players can enable, change or disable a secondary game login code. Use 6–8 digits, including leading zeros (0057232A and 00572330). Changes require the password and any existing code. The website stores a bcrypt hash and shows only whether a code is enabled. The gateway prompts with 2116 and answers keypad entries with A117. The success byte 3 records accepted terms, while the last byte on a failed entry counts attempts (00587C40 and 0100BB7D).

Apply the website login code migration before updating the portal. New provisions and upgrade-grants.sql also include the column grant. Reload the portal and restart the gateway. Existing signed-in game sessions do not need an agent restart.

## Last logout on the character list

The last logout in B007 is a UTC calendar timestamp. The client displays the month and day fields directly, starting at one. Only the roster applies this conversion to the zero-based fields of `PackedSilkroadTime`. The server drops PostgreSQL microseconds for the packet and preserves them in storage. Zero means no usable logout. The separate deletion countdown stays in minutes.

On local 1.711, set two offline test characters' last logout to 27 December 2026 at 17:15:00 UTC. Add 987654 microseconds to just one. Before the fix, the first displayed month 11 and day 26. The fractional one displayed zeros. After the fix both displayed month 12, day 27 and 17:15. Select each before entering the world, since logging out updates the timestamp. After reconnecting, the character awaiting deletion still displayed the original date alongside the countdown. The other character displayed its new logout time.

## Client requests

| Request | Server behavior |
| --- | --- |
| 0x7023 | Reads a two-byte final heading. On foot, finish the last projected waypoint on arrow release. Other stops retain their immediate halt and combat and pickup protections. |
| 0x704F | Handles walk, run and sitting through the agent. Successful state changes use 0x30BF. The native 0xB04F handler treats success as unexpected. |
| 0x747D | Returns an empty mentor page via 0xB47D. No mentor registration or recruitment database exists yet. |
| Character list action 9 | Refreshes job distribution on startup and calculates both whole percentages from the actual counts. |
| Character list action 0x10 | Reads a length-prefixed character name followed by 1 for Hunter or 2 for Thief. Validates roster ownership, stores the job for the account and shard, then acknowledges it. |

## Up arrow followed by a mouse click

In the local 1.706 client, holding Up for 6.8 seconds on foot sent 192 four-byte `0x7021` requests (direction, move flag and heading). Release sent one two-byte `0x7023` heading. No current coordinates arrived during the run. Clicking the ground then sent a nine-byte `0x7021` destination.

A directional run projects a `0xB021` destination 40 metres ahead and refreshes it after 24 metres. On release the client finishes the last advertised leg. The agent remembers the rounded destination and continues toward it at the current speed without projecting another one. Walls, new destinations and movement restrictions still apply. The next mouse move starts at the current server position.

When an on-foot runner enters another player's view mid-leg, the group spawn includes the active waypoint. On the local 1.711 client, the spawn alone left the runner stationary. After the group ends, the server sends that observer a B021 from the runner's current position to the same rounded waypoint. This also covers the remainder of a leg after releasing Up. A new or refreshed leg uses normal movement distribution. No extra waypoint is projected.

## Interrupted movement

A click less than one field unit (10 cm) from a moving character cancels the current route. A movement block such as Bind also cancels the route. A direction aimed into a closed region gets a waypoint on the open side, and the server checks each actual stride as before.

When a route is interrupted, the agent sends the player and nearby observers a B021 with both source and destination at the stop, followed by the exact B023 position. This replaces the predicted waypoint. Field destinations stay below 1920 when rounded, while dungeon coordinates remain signed. Outdoor walls keep their separate collision behavior documented in [Walls outdoors](systems/walls-outdoors.md).

## Hunter selection disconnect

Two official logins reached character selection. The first Hunter confirmation disconnected on unknown action 0 and the second on 71 after consuming 0. The discarded bytes were the high byte of the name length and the G in GuildTest. The native request writer at 0xEC71B0 calls 0x876020 to write a 16-bit length and the character name before the one-byte job. The old decoder consumed only the length's low byte as the job. The corrected test checks the entire buffer, including truncation before the job. The zero-action workaround was removed. A confirmed choice affects the account on that shard. No job is assigned by the test on the live account.

Confirm walk, run, sit, stand and stopping continuous movement in the official client. A second observer should see position and posture changes. The Rust movement extension remains available. Stall opening (0x70B1), settings (0x7402) and 0x3091 need further verification before implementing state changes.

## Verification on December 21

After the named job request fix, a third official session reached the roster at 01:37:40 local time. The agent confirmed Hunter at 01:37:47, and a separate database read confirmed job 1. GuildTest entered the world at 01:37:54. The agent recorded sit and stand at 01:38:05 and 01:38:07, followed by movement, combat and a region crossing. See `logs/agent-job.err`. These sessions did not reproduce the earlier null read. They do not establish its root cause.

The final server suite passed 100 tests. Three additional PostgreSQL tests passed separately using temporary tables for mailbox privacy, attachment claims and quest progression. The Rust client passed 144 tests outside the login probe. After restarting the final agent, the probe returned all three characters in 20.07 seconds with a 9.663-second simulated user pause and 0.26 seconds without a pause. The account never entered the world in those checks.

For logs, see `target/motion-suite.log`, `target/motion-db.log` and `target/motion-quest.log` in the emulator and `target/login-client-suite.log`, `target/motion-roster-9663.log` and `target/motion-roster-0.log` in the Rust client.
