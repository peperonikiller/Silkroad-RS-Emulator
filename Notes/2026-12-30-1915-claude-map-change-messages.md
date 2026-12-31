# Friend messages during a map change

Claude (RobinNoop) · In progress · Owner-assigned. Priority 12.

**Branch and pull request:** `fix/messages-during-map-change`
Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8238976632

**Matching work in the other repository:** none

**Files and packets:** `game/friends.rs`, `docs/server-notices.md`, `docs/official-social-1696.md`. `3B07`, `7302`, `B302`, `B310` to `B312`, `3305`, unchanged in layout. No migration.

## Changes

- The official client crashed when a friend signed in while the player was on a loading screen (30 December, 18:47, `00511666`, message `3B07`). The Community window does not exist then. The server now keeps all friend messages for that player, in order, and sends them when the map change is over.
- Read in the client which other messages use the same window. Guild, guild war, party, union, exchange and mail already wait for the end of the map change.

## Verification

- Pending.
