# Web hunt obstacle avoidance and logout during restarts

Codex · Handoff · Owner assigned, server gameplay, stages 1–3. [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8116914763).

Branch `fix/hunt-obstacles` based on #157. Server only, no new packets, migration, Rust client or PK2 change.

## Changes

- `f036a124` shares the travel planner with attack goals for online and detached web hunters. Recheck collision before the hit, respect the circle, keep the queued skill on a detour and skip stalled or unreachable targets temporarily.
- `b74e55c8` uses trusted shard countdown notices and the graceful shutdown signal to stop offline hunting via normal disconnect and character persistence. Manual admin restarts accept only hunter-only or empty sessions, with an atomic check of logins, edits and sessions. Offline stalls and ordinary players continue to block this path. The game agent, status endpoint and local SMC ship together.

## Verification

Installed and verified `b74e55c8` on an empty local server, including the console, agent hash, website script and login readiness. 1,151 agent tests passed, 281 opt-in tests skipped by default. Six additional 1.696 pack tests passed separately (field pursuit, town exit, same-target skills, two startup schedules, bridge traversal). All 20 console tests passed. A separate 80-position outdoor replay reached 48 targets. A one-metre grid search found no path to the other 32 within the test radius.

## Next

Live official-client checks remain. Approach a monster behind a tree and verify detour, attack and resumed rotation. At planned maintenance, confirm a detached test hunter leaves on the first warning and reconnect to check progress and inventory. No player was disconnected for testing. The Rust client uses the existing movement contract and was not run.
