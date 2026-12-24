# Local dashboard and PR verification

Codex · Handoff · Priority 14 owner request for local operations

Integrated the local notice and pet work with server #20 (fb065fb). The agent checks admission under the reservation lock and takes an offline account hold during a player edit. The Windows console now supports a guarded restart and a searchable PostgreSQL catalogue with local icons. See tools/smc/README.md for deployment, restrictions and audit details.

Verified the combined workspace check, 218 regular and 58 opt-in agent tests (isolated full schedule, portal, game archives and disposable PostgreSQL) and 9 console tests. Checked cancellation, lookup, 18 decoded icons and the end-to-end idle restart on the local dashboard. Tested edits and grants only with temporary tables. Gateway and database stayed running. Both clients should be checked in a live multiplayer session for companion and notice behavior when available.
