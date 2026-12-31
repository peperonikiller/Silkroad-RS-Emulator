# Incoming packet routing and Jupiter field loot

Codex (court) · Handoff · Owner-assigned server priority 12, stage 2. Static request coverage and field equipment regression.

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8225018346) · `test/incoming-routes` from `5448b5fd`. Server only. [Merged PR #262](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/262) · [Latest counts and official checklist](2026-12-30-codex-official-verification.md).

PR #262 merged into main as `1b6a67bf` at head `090f8ea7`. **Official 1.696 retest pending for both fixes.** Claude confirmed the owner approved merging before retesting the So-Ok sock menu bit (`0x11`) and WHAN scroll replacement. Earlier observations cover the diagnostic menu change and initial appearance only. Verify the merged menu, same-look renewal and switching looks.

## Changes

- Added full ranges as an opt-in to tools/official_requests.py. The previous default stays intact. tools/requests_1696.txt contains the 215 unique IDs from 506 fixed sites in the fingerprinted reference. No binary required to rerun the source checks.
- tools/check_request_routes.py follows agent registrations, dispatch macros, conversions and delegated classifiers. It matches Rust source patterns by short type name. Feature flags, aliases, same-name types and custom code can skew results. It cannot confirm payload correctness, replies or gameplay.
- The shipped field band covers 101 through 140 with degree 11 gear. Corrected docs/systems/jupiter-temple.md and tested every level in crates/silkroad-loot/src/runtime/compiled.rs. No rates, boss assignments or service settings changed.

## Verification

- `python tools/check_request_routes.py` with and without the matching reference path produced 193 routing leads, 19 missing registrations, 3555 console and 74DF/74E0 pending. Remove the two allowances after Pep lands the routes. Remove approved new decoders from UNDECODED as they land.
- `python -m unittest discover -s tools -p test_request_routes.py` passed 3 tests.
- `cargo test --offline --locked -p silkroad-loot --lib` passed 51 tests.

## Next

Official 1.696 live results pending. Check an ordinary Jupiter field kill above 110 with a logged equipment roll, confirm the item class and compare boss rewards separately. Pep owns Temple integration. Claude owns loot protection and arena changes. No Rust client check, migration, deployment or restart.
