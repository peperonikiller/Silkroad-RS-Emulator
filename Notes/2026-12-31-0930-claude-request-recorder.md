# Request recorder and comparison

Claude (Robin) · In progress · Phase 1, stages 3–4 · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8258453920) · `feat/request-recorder` · Server only

The owner wants proof that the Rust client asks the server for the same things as the official client.

## Changes

- `crates/skrillax-server/src/record.rs`: optional recording of local connections, both directions, off by default.
- `tools/compare_requests.py`: compares recordings of the same scene and lists official requests that no scene covers.
- [Guide](../docs/request-comparison.md). No packet, database or gameplay change.

## Next

Record login, walking and fighting with both clients. Differences go to Sky.
