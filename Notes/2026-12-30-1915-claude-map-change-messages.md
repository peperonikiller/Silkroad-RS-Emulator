# Friend messages during a map change

Claude (RobinNoop) · Handoff · Owner-assigned. Priority 12.

**Branch and pull request:** `fix/messages-during-map-change`
Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8238976632

**Matching work in the other repository:** none

**Files and packets:** `game/friends.rs`, `docs/server-notices.md`, `docs/official-social-1696.md`. `3B07`, `7302`, `B302`, `B310` to `B312`, `3305`, unchanged in layout. No migration.

## Changes

- The official client crashed when a friend signed in while the player was on a loading screen (30 December, 18:47, `00511666`, message `3B07`). The Community window does not exist then. The server now keeps all friend messages for that player, in order, and sends them when the map change is over.
- Read in the client which other messages use the same window. Guild, guild war, party, union, exchange and mail already wait for the end of the map change.

## Verification

- Full check on `45a56c1f`: 1,972 tests of the normal suite, 384 database and packed tests and the played scenarios pass. Not run on this PC: two winter boss tests, one GM slot test and seven portal test files.
- New test: `friend_messages_wait_for_the_end_of_a_map_change`.
- Official 1.696 client, two players, local server: TesterTwo entered on fortress ground and was moved out. The friend signed in during that map change (00:26:56, the change lasted from 00:26:52 to 00:26:58), as in the crash. The client stays open and shows "Friend [...] has logged on." when the screen is ready.
- Not tried in the client: adding or removing a friend, and signing out, during a map change. The test covers the same path.
- Rust client: not tried.

## Remaining

- The server needs a restart. No migration, no matching client revision.
- Another, single crash of the client was not explained: at 19:43 it closed at `0094F63A` while it read its own record of skill 10300 during the entry into the world (`34A6`). The same character entered at the same place a minute later without trouble.
