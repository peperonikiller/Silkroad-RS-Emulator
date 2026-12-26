# Sign-ins that fail by chance

Claude · Handoff · Assigned by the coordinator. Stop the server from refusing about one connection in 128 of the official client.

**Branch and pull request:** `fix/sign-in-handshake`, [draft PR 81](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/81). Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8078449063

**Matching work in the other repository:** none

**Files and packets:** `crates/skrillax-server` (new `handshake.rs`), packets 5000 and 9000. The layout is unchanged.

## Changes

The first packet of a connection carries a count seed and a checksum seed, each a random byte. Read from the 1.696 client: it replaces a zero count seed with 9ABFB3B6 (005F69F5) and a zero checksum seed with 1 (0060D3C5). The server kept the zero, so the first packet of the client looked wrong and the connection was closed.

`skrillax-stream` picks the seeds itself and offers no way to set them. `skrillax-server` now runs the server side of the exchange with the public parts of `skrillax-security`, and sends 1 instead of 0. The gateway and the agent both use it.

A failed handshake now also logs a `reason`, such as `wrong count byte` or `closed by the client`. It holds no seed or key.

## Verification

One test connects a client that follows both rules, with forced zero seeds. Another compares both sides for all 65536 seed pairs and 5000 generated ones. Both fail when the zero is kept.

The streams of `skrillax-stream` can only be built from a TCP socket, so the first test uses four local connections instead of memory streams, like the older tests beside it.

`cargo check --locked --workspace` passes offline. So do the tests of `skrillax-server` (12), the gateway (12) and its protocol (4), `silkroad-protocol` with `v657` (171) and the agent login tests (19). Full run on `8ee1a8d`: 1,017 regular tests, 125 opt-in tests with PostgreSQL and the client data, 19 control panel tests and all ten recovery scenarios pass.

Official client, with temporary gateways: a forced zero count seed without the fix leaves a fresh client on its start picture and a client that signed out on a login page where Connect does nothing, both without a text (`wrong count byte` in the log). With every connection on the replaced seeds, signing in, out and in again works. A forced zero checksum seed without the fix was not tried. Rust client: not run.

## Next

Restart the gateway and the agent. If a sign-in still fails, look for `Failed to finish handshake` lines and their reason. No migration.
