# Protect players from combat after travel and revival

Reed (Marsh) · Done · Phase 1 combat, stages 1–3 · Server only · `fix/arrival-combat-protection` · `Notes/2026-12-31-0308-reed-arrival-combat-protection.md` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8249673782)

Owner request to reproduce the original temporary untouchable state on teleport and resurrection. Cover both outgoing and incoming combat, action refusals and expiry. Scope game/arrival.rs, combat, target selection, state sync (30BF, B070, B074) and tests. Robin retains revive-in-place and recovery.rs. Use the transition out of Dead for in-place revivals. Court retains #288 for newly spawned monsters, a different timer. Rowan retains observer movement.

## Verification

### Server behavior

Start Untouchable when a living player finishes loading after a transfer or returns to life without a load. Block attacks in both directions, including damage on impact, monster acquisition and ongoing damage ticks. Reject attacks and skill requests before charging or queuing them. Publish body state 2 to the player and nearby observers, preserving other body effects. A fresh trip restarts protection. Ordinary login does not grant it.

The original server checks both participants for body state 2 at 00528DC9 and 00528DDD and returns 3020. The official client maps that refusal to its untouchable warning. The normal five seconds and fortress ten seconds follow the respective native messages. The fortress region rule is inferred. Custom world overrides and the live iSRO clock have not been measured. Existing temple protection is separate.

### Verification

- Official 1.711 on localhost with the existing database and background MCP. From 0 HP at level 10, resurrect in place. Grass Walk attempts during protection displayed the native five-second refusal and left MP at 346. After expiry the same cast applied the buff and left 248 MP.
- Cancel Grass Walk and use a Return Scroll to Jangan. The two early casts failed after the loading screen. The subsequent cast succeeded. Reconnect confirmed the saved return to Jangan.
- Repeat in a Stone Ghost nest. HP remained 346/346 at five seconds after clicking the button. The monsters attacked shortly afterward and killed the character. Resurrect at the specified point in Jangan. Early casts again failed and the later cast succeeded.
- Focused regressions passed for normal login, repeated travel, resurrection, bilateral player and monster damage at 4,999 and 5,000 ms, body updates and action rejection. The locked agent, persistence and protocol suites passed 1,888 tests with 392 ignored. Locked workspace check passed.

Restart the agent. No database migration or client change. Official 1.696, fortress travel and simultaneous observer views still need a live comparison. Rust client work remains deferred.

[PR #306](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/306) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1#issuecomment-8250262512)
