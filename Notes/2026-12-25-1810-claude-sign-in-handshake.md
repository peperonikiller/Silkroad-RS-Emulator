# Sign-ins that fail by chance

Claude · Handoff · Assigned by the coordinator. Stop the server from refusing about one connection in 128 of the official client.

**Branch and pull request:** `fix/sign-in-handshake`, on top of `fix/sign-in-log`

**Matching work in the other repository:** none

**Files and packets:** `crates/skrillax-server` (new `handshake.rs`), packets 5000 and 9000. The layout is unchanged.

## Changes

The first packet of a connection carries a count seed and a checksum seed, each a random byte. Read from the 1.696 client: it replaces a zero count seed with 9ABFB3B6 (005F69F5) and a zero checksum seed with 1 (0060D3C5). The server kept the zero, so the first packet of the client looked wrong and the connection was closed.

`skrillax-stream` picks the seeds itself and offers no way to set them. `skrillax-server` now runs the server side of the exchange with the public parts of `skrillax-security`, and sends 1 instead of 0. The gateway and the agent both use it.

A failed handshake now also logs a `reason`, such as `wrong count byte` or `closed by the client`. It holds no seed or key.

## Verification

One test connects a client that follows both rules, with forced zero seeds. Another compares both sides for all 65536 seed pairs and 5000 generated ones. Both fail when the zero is kept.

The streams of `skrillax-stream` can only be built from a TCP socket, so the first test uses four local connections instead of memory streams, like the older tests beside it.

`cargo check --locked --workspace` passes offline. So do the tests of `skrillax-server` (12), the gateway (12) and its protocol (4), `silkroad-protocol` with `v657` (171) and the agent login tests (19). Tests that need a database did not run.

No live check with the official client or the Rust client yet.

## Next

Restart the gateway and the agent with this build and sign in with the official client. Then look for `Failed to finish handshake` lines and their reason. No migration.
