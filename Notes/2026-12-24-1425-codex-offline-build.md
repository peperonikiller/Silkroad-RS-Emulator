# Build without PostgreSQL credentials

Codex · Done · Owner request for a clean server build without a database login. Build and database checks completed.

**Branch** `fix/offline-server-build`

**Matching work** No client change.

**Files and packets** Cargo settings, SQLx metadata, migration helper comment and server documentation. No packet changes.

## Changes

A clean checkout of dd98369 failed at the SQLx macros without DATABASE_URL. Cargo now uses the checked-in PostgreSQL query descriptions by default. The server build skips the standalone packet viewer, which requires a native pcap SDK. Runtime configuration and authentication are unchanged.

## Verification

- Migrated a fresh PostgreSQL 16 database. Compared all 28 generated query descriptions with a read-only online workspace check against the local play database. All 28 matched byte for byte. The running game agent reported healthy and accepting.
- Built the default packages with `cargo build --locked` from a fresh export without .env or DATABASE_URL. Also ran `cargo check --locked --workspace` with an unreachable DATABASE_URL and no SQLX_OFFLINE override. Both passed.
- The agent, protocol and persistence suites passed 864 tests with 110 opt-in tests skipped. Separately ran the shared hotbar round trip on the disposable database. It passed.
- An explicit workspace build reached the packet viewer and failed to link wpcap.lib on this machine. The default build needs no pcap SDK. No official or Rust client interaction changed or was retested.

## Next

No migration, deployment or restart required for this fix. Refresh the metadata after query or schema changes as documented in README.md.
