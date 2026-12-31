# Request recorder and comparison

Claude (Robin) · Done · Phase 1, stages 3–4 · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8258453920) · `feat/request-recorder` · Server only

The owner wants proof that the Rust client asks the server for the same things as the official client.

## Changes

- `crates/skrillax-server/src/record.rs`: optional recording of local connections, both directions, off by default.
- `tools/compare_requests.py`: compares recordings of the same scene and lists official requests that no scene covers.
- [Guide](../docs/request-comparison.md). No packet, database or gameplay change.

- `full_schedule.rs`: the ritual ghost test waits out the arrival protection of #306, which refused its immediate attack.

## Verification

Recorded login, walking and one fight with the official 1.696 client on a local server from this branch, two takes each. Both takes of login and of walking hold the same requests in the same order. Sky recorded the same scenes with the Rust client from 20b737b.

- Walking: same requests.
- Login: the Rust client left out 70DE and 750E, opened a second gateway connection, swapped 6101 and 6107, and sends 3537 with 00 instead of 01. The empty password in 6103 is intended.
- Fight: the official client attacks with 7074 and sends 7045 for the same monster at once, and picks up without 704B.

Unit tests cover hidden contents, foreign addresses and each kind of difference. Full check on 65ed6f28: all suites and twelve recovery scenarios passed. Not run here: two winter boss tests, one GM slot test, the portal files.

## Next

Sky fixes the differences in the Rust client. 205 of the 215 official requests still need a scene. No migration.

## Addition, 31 December

The tool no longer reports the player or entry ID at the start of 703C, 7060, 706A, 706B, 7081 and 7168 as a difference. Two-player scenes are stored as one scene per connection. 39 of 215 official requests are recorded.
