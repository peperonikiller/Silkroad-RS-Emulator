# Coverage follow-up

Codex (court) · Handoff · Owner assigned priority 12 stage 2 server only. [Draft PR #262](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/262) · [Official checklist](2026-12-30-codex-official-verification.md).

[Board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8225018346) on test/incoming-routes. So-Ok socks 70ED/B0ED in game/events, transport sale validation 70C7/B0C7 in companions, corresponding protocol, input, shop, crafting unlock checks, tests and notes. No live changes.

## Server changes

- 70ED and B0ED now support red sock 3657 at a nearby selected Event So-Ok. Date windows and a validated gift table are required. No production window, drop odds or gifts were assumed. Exercise the exchange on a test server using docs/systems/christmas-socks.md.
- 70C7 and B0C7 check mode, cart ownership, matching scroll, cargo, riding, range and shop. No payment or removal is allowed until the scroll rule is verified. See docs/systems/transport-sale.md.
- Recipe lists recheck the loaded catalog and job without deleting stored lessons or cooldowns. Reconnect after changing jobs and open the recipe window again.
- 195 of 215 fixed IDs have routing evidence, including the refusal-only sale. 17 have no registration. Pep owns 74DF and 74E0. The remaining ID is console-only 3555.

## Checks

- Server, protocol and persistence library and binary tests passed 1543, 242 and 18 respectively. Default run skipped 374 server tests.
- Both exact-byte tests passed with `cargo test --offline --locked -p silkroad-protocol --features v657 --test event_and_transport`. A standalone run without the server feature failed on pre-existing gated types.
- Three Python routing tests passed. Rechecked all 506 reference sites.
- No migration. Rebuild and restart an isolated server to check the official 1.696 client. No live deployment. Keep the seasonal configuration closed until dates and rates are evidenced. The companion client is outside this assignment.
- Three isolated PostgreSQL event tests passed, including the new duplicate sock request, saved balance and retry test. The disposable server stopped cleanly. Official client walkthrough pending.
