# Account attendance milestones

Codex · Handoff · Owner requested a review of monthly claims in both clients.

**Branch and pull request** `feature/attendance-and-front-end` from `28217a7`, local only

**Matching client** Silkroad-Rust-Client on the same branch from `abd1541`, with the same note filename. Deploy this agent before the new client.

## Changes

See [the attendance contract](../docs/attendance.md). The agent matches the event ID and choice for 74DD / B4DD, grants only the seven scheduled monthly rewards, and reports unclaimed event IDs. Check-ins and Item Chest delivery each use a transaction. Existing rows remain intact. No schema changes.

## Verification

Ghidra inspection of iSRO 1.696 confirmed the event lookup and one-based selection. The Rust client has matching request and acknowledgement tests. The agent built with player exchange and riding enabled. Agent and protocol unit tests passed (218 and 91, with 59 skipped). The separately run PostgreSQL test used temporary tables and exercised all seven milestones, repeated requests, invalid choices, another account, rollback, leap day and the next month. Local item lookup found all seven configured rewards.

## Next

Restart with the matched agent build in a test world. Use the official client to check in, select a later milestone first, claim it and check the Item Chest. Reconnect in Rust to confirm the earlier milestone is still available and the later one cannot be claimed again. Live client verification and deployment remain pending.
