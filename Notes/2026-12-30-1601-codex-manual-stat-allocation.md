# Manual STR and INT allocation

Codex (Marsh / Reed) · Handoff · Phase 1, stages 1–3. Levels and stat points, tested locally.

Branch `test/manual-stat-allocation` · [PR #256](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/256) · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8236007444)

## Changes

Added a regression test in `silkroad-agent/src/game/stats.rs` for STR (7050/B050) and INT (7051/B051). It gives a player the normal level-up award, checks both replies and resource limits, then submits two STR requests in one tick with a single point left. One succeeds. The second and a later INT request fail without changing either stat or limit. Gameplay code is unchanged.

## Verification

On December 30, 2026, used the official 1.711 client with keyboard, mouse and screenshots on the local server at `ffc80733` and checked the existing PostgreSQL database. The allocation handlers and stat components are unchanged at the branch base `8780663f`.

Start a level 1 Chinese character at 117/118 EXP with 20 STR, 20 INT and no available points or equipment stat bonuses. Kill a normal Mangyang, open Character and compare the following expected values with the panel and saved attributes.

| Action | STR | INT | Free | Max HP | Max MP |
| --- | ---: | ---: | ---: | ---: | ---: |
| Level 2 after kill | 21 | 21 | 3 | 214 | 214 |
| Click STR | 22 | 21 | 2 | 224 | 214 |
| Click INT after town resurrection | 22 | 22 | 1 | 224 | 224 |
| Double-click STR | 23 | 22 | 0 | 234 | 224 |
| Restart and re-enter | 23 | 22 | 0 | 234 | 224 |

All rows matched. The character died between the first two clicks and kept the allocation through town resurrection. The final restart saved current HP/MP at 227/218. After reconnect the panel and database both showed 228/219 during regeneration, 23 EXP and no available points. The database retained 100 skill EXP. The client double-click confirms the visible result only. The automated test exercises both requests explicitly.

Workspace check passed. The locked agent, protocol and persistence suites passed 1,799 tests with 373 ignored. The focused stats, EXP and combat stats run passed all 14 including the asset checks. Removed the disposable character, account and items after logout.

## Next

Official 1.696 and equivalent live iSRO observations remain open. Rust client work is deferred. No matching client change, migration or server restart is needed.
