# Balloon Carnival scheduling

Codex · Handoff · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8125170225) · feature/seasonal-manager after 7cfa02e0. Owner assignment. Admin schedule for the current Carnival, game event doors and public report. Preserve hourly claims, prizes and other events. Verify local midnight, restarts, admin edits and public visibility. Server and portal only.

Owner assignment ahead of roadmap repairs. The server's event doors, seasonal plan and world report now share a single optional Carnival window. Admin, history and public Events show Chicago dates. The old daily schedule applies only before takeover. No protocol or Rust client changes. See [seasonal events](../docs/systems/seasonal-events.md).

Verified six Carnival cases, 1,163 default agent tests, nine isolated event checks and three world simulations using the updated official pack. Portal tests passed (42, nine database cases skipped). Isolated browser checks covered a Tokyo browser saving Chicago midnight and the two daylight saving transitions. No new 1.696 in-game walkthrough.

Installed with the shard empty. The agent accepts logins. The installed manager and public Events report agree on Carnival as the only active event, ending at 00:00 Chicago time December 28, 2026. Tested expiry and restart in isolation. Real-time midnight and in-game verification remain unobserved.

[PR #161](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/161) combines these changes on 85aeafb3. Verified the installed agent and portal against the tested files. The pre-merge run passed 1,163 default agent cases, 54 targeted cases with isolated PostgreSQL and client data, three world simulations and 42 portal tests. Nine portal database cases skipped. No additional migration or pack update required for this merge.
