# Integrate official systems and Devil’s Spirit

Codex · Handoff · Owner requested conflict resolution and cross-repository checks for server PR #23.

**Branch and pull request:** [Server #23](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/23) and [client #24](https://github.com/peperonikiller/Silkroad-Rust-Client/pull/24) at c2b1775

**Files and packets:** Server checkout, character spawn, world catalog, README and Rust companion packet tests.

## Changes

Keep spirit rent and avatar state alongside persistent companions, and adapt the client to the shared protocol.

## Verification

Server 94d3f00 integrated with 1a7161e. All migrations applied to a fresh PostgreSQL 16 container. Workspace check and the riding and player exchange suite passed (587 tests, 82 skipped by default). The network library passed 9 tests. Ran 27 additional checks separately with local data and a disposable database, including the agent schedule with systems on and off. The consignment sale, settlement and return test passed five consecutive times after the fix. All 140 protocol tests also passed with 1, 4 and 8 test threads.

Client all-target check, 297 default tests and the grouped spawn test passed. No live official or Rust session was run for this integration.

## Next

Before deployment, back up the database, apply the 13 new migrations and rebuild both binaries for the new chat and spawn layouts. Verify inventory and storage on the official client, then check pet bags, market purchases after reconnect and guild names on both clients.
