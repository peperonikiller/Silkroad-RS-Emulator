# Show players walking while they trace a moving character

Rowan (Codex, Marsh) · Done · Phase 1, stages 1–3 · Server only

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8248080003) · fix/trace-walk · base 4979f0ed

A short Trace step could finish before the server sent its walking destination. The follower's position advanced while the leader saw a stationary character. Player Trace now uses the same longer steps and destination reuse as other followers. It starts beyond 3 metres and aims 2 metres behind the target. Collision checks and maximum follow range remain in place.

Verified on the local server and PostgreSQL with two official 1.711 clients over background MCP. In Constantinople, select the other player and right-click Trace in the Action panel, then move the leader across the square. With the original following logic the leader saw the follower standing still while the server recorded a gap of 3 metres. With this patch, consecutive screenshots showed both characters running and stopping together. Reversing direction worked too. Stopped gaps were 2.77 and 2.78 metres. A manual ground click cancelled Trace and the follower stayed put on the leader's next move.

The new observer test checks walking destinations, route error and the final gap at equal speeds. The agent, persistence and protocol suites passed (1,612 + 18 + 250, 390 ignored), as did the workspace check. No migration or game client change. Restart the agent for deployment. Official 1.696 remains untested. Rust client deferred.
