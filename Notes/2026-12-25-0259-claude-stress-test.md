# Stress test for the agent and the gateway

Claude · Handoff · Assigned by the owner. Find crashes, hangs, stuck sessions and lost data with many scripted players, abrupt disconnects and hostile input.

**Branch and pull request:** `test/stress-probe`, [draft PR 65](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/65) · [Shared claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8060616346)

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/examples/stress_probe*`, `tools/recovery/Test-Stress1696.ps1`, `docs/stress-test.md`, `silkroad-agent/src/net/registry.rs` (moved out of `net/mod.rs`), and the fixes below. No packet layout changes, no migration.

## What changed

- A new stress test, see [docs/stress-test.md](../docs/stress-test.md).
- A quick slot value above `i32::MAX` was stored as a negative number, and the character could never enter the world again. It is read back as the same 32 bits now, which also frees characters that are already locked out.
- PostgreSQL can refuse a SERIALIZABLE transaction with 40001. Trades were cancelled then, and a refusal at COMMIT closed both sessions. Trades and stall sales are repeated now, and purchases also when COMMIT reports it.
- `Test-Recovery1696.ps1` points its agent to a closed port. Before, it tried the shard of a running local server, which refused it.
- Two reasons to close a session in one tick logged a warning of six lines each time.

## Verification

- Stress test, 100 players, 360 seconds, seed 31: PASS, 3.9 million packets. About 5,900 connections were lost at 13 moments and restored. Gold and arrows were unchanged, no agent panic in any run, and a player who stood apart waited 125 ms at most. The default settings (20 players, 60 seconds, seed 1696) pass too.
- Each fix has a test that failed before it. The trade test needs a disposable database and ran against one, together with the checkout, stall and consignment tests.
- 1,018 regular tests, 125 opt-in tests with PostgreSQL and the client data, 19 control panel tests and all ten recovery scenarios passed on `ca9c9a0`.
- Official client and Rust client: not tested.

## Next

- Under the same flood, single answers to uninvolved players took up to 2.6 s while other builds used the whole processor. On a quieter machine the slowest took 125 ms. No single request is slow. It was not looked into further.
- Not fixed: unreadable packets are logged with a limit per connection only. A client that reconnects all the time can fill the log.
- The official client was not used. Restart the agent to deploy the fixes.
