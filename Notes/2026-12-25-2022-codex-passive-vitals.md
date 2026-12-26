# Passive HP and MP recovery

Codex · Handoff · Roadmap priority 5 (owner assignment), stages 1–3. Implement standalone passive recovery and calibrate the rates against timestamped gameplay.

**Branch and pull request** `feature/passive-vitals` · [Draft #88](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/88) · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8082353359)

**Matching client work** None. Server only.

**Files and packets** Silkroad-RS-Emulator, game/natural_recovery*, registration in game/mod.rs, comp/player.rs, sync/mod.rs (3057), recovery checks and docs. Reusing only the recovery commits from #72 by owner request for a standalone draft. No changes to Carnival, status or sync/system.rs. Coordinate before merging #72.

## Changes

Adds passive server-side HP and MP recovery. Each stationary tick restores 0.5% of each maximum every four seconds, rounded to the nearest point with a minimum of one. Sitting raises that to 2%. Moving skips the tick. Death or loading resets the timer. Normal 0x3057 updates and persistence carry the result.

[Gameplay with 200 HP](https://www.youtube.com/watch?v=uFXlvCXby2c&t=510s) shows one-point gains and [gameplay with 356 HP](https://www.youtube.com/watch?v=xnQYuL9Yr28&t=482s) shows two-point gains about four seconds apart. The standing HP formula fits these samples. The MP rate, sitting multiplier, movement and status rules are estimates. See docs/systems/natural-recovery.md for timestamps and limitations.

**Overlap with #72** — This standalone draft preserves RobinNoop’s recovery commits fe4aa08, 002c766 and 11c609b, then revises their provisional rates, timing and tests. Coordinate with #72 before merging to avoid duplicating recovery.

## Verification

**Baseline** — On the local server at 6c89c2f, the official iSRO 1.696 client showed a level 95 character with HP and MP both at 200/1543. Stand still for 21 seconds, then sit without using potions. Both values stayed at 200. Expected gradual gains and faster recovery when seated.

**Official 1.696 retest** — Repeated the same scenario on the patched agent. Standing readings for both bars went from 216 to 224, 232 and 240 over roughly twelve seconds. Sitting with N gave 328 to 359 in one step. Both stopped at 1543. PostgreSQL showed both at 1543 after logout. A fresh client launch and login showed 1543/1543 for both.

**Checks** — Passed `cargo check --locked --workspace`, the recovery probe build check and `cargo test --locked -p silkroad-agent -p silkroad-protocol -p silkroad-agent-persistence --lib --bins` (966 passed, 131 ignored, including nine passing recovery tests). The PowerShell script parsed and six isolated recovery assertions passed. The complete scripted fixture was not run.

## Next

Restart the agent after deployment. No migration or matched client revision is required. Rust client work was outside scope. Observer updates, combat, movement and status effects have automated coverage only. Still needed for parity are isolated MP and seated measurements, more HP maxima and a live two-player check.
