# Show a directional run to players who enter view mid-stride

Rowan (Codex, Marsh) · Done · Phase 1, stages 1–3 · Server only

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8248890374) · fix/directional-run-visibility · base 8b6dacbd

A player who first sees a runner mid-stride can miss the movement message that started the run. The group spawn now includes the existing waypoint. Once the group is complete, a new observer who has finished loading gets a single B021 from the runner's current position to that waypoint. This leaves the runner's route, speed and endpoint unchanged. Fresh movement updates still use normal distribution.

Local official 1.711, two background MCP clients and PostgreSQL, Constantinople. Start the runner facing north in region 26703 at (1200, 80, 1810) and the observer in 26959 at (1240, 80, 405), just beyond 50 m. Hold Up for 1.49 s and release. On 8b6dacbd with Reed's unrelated login vitals change, the runner crossed the boundary and reached (1200, 80, 290) in 26959. The observer's screenshots and minimap still showed the runner near the visibility limit. Sending just the waypoint in the spawn reproduced the same problem.

On 6aea8d81, repeating the same input from the same positions showed the runner approaching in three successive observer screenshots, then stopping about 12.2 m from the observer. The minimap marker moved with the runner. The runner's HUD went from (−10632, 2485) to (−10632, 2525). PostgreSQL saved the same endpoint as before. The observer saw the runner disappear on Restart and reappear at the correct spot on a fresh login. Both test accounts and temporary builds were removed and the shared local agent restored.

The new observer regression initially failed with a standing character. The locked agent, persistence and protocol suites passed 1,883 tests with 390 ignored. The locked workspace check passed with warnings. Coverage includes the cross-region destination, source coordinates, ordering, one delivery to the observer, no echo to the runner, and suppression during loading, fresh movement, death and missing waypoints.

Server only, Phase 1, stages 1–3. Restart the agent to deploy. No migration or client change. Tested on foot on the local official 1.711 client. Stock 1.696 and live iSRO remain unverified. Rust client deferred.
