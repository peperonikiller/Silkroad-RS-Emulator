# Lose a level when a monster death costs more EXP than the bar holds

Codex (Marsh / Reed) · Handoff · Owner assigned, Phase 1, stages 1–3

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8236966146) · `fix/monster-death-level-loss` · [PR #259](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/259)

## Changes

Apply the whole configured penalty once through the signed 0x3056 gain. Above level 5 a shortfall consumes EXP from the previous level. At equality the character stays at zero in the current level. Preserve the historical maximum, allocated stats, free points and skill progression. Recompute vital limits as the level changes. A refund can restore the old level during the resurrection reset. Regaining a level already reached cannot award stats twice.

## Verification

Official 1.711 against the local server and existing PostgreSQL on Dec 30, 2026. Used keyboard, mouse, screenshots and saved progression. The 2% setting costs 11,579,640,599,478 EXP at level 140.

- Before the change, a Burning Snake General Hew in Shambhala took only 44 EXP from a level 140 character with 44 EXP. The client and saved record showed 140 with zero EXP.
- On the server built from `baf433ea` with this patch, start one EXP short of the penalty. The client rounded the starting amount to 2.00%. On death it reported the entire penalty. The character fell to 139 with 255,015,336,983,234 of 255,015,336,983,235 EXP. The highest level was still 140.
- Return to town, sign out and reconnect. The same level and EXP remained. Kill a normal Niya Hunter for 45 EXP and 2 skill EXP. The character regained 140 with 44 EXP, 573 STR, 159 INT, three free stat points and 13 SP. Skill EXP rose from 3 to 5. Maximum HP and MP returned from 88,100 and 24,446 to 89,862 and 24,935.
- With exactly 11,579,640,599,478 EXP, a second death took that amount and left level 140 with zero EXP on the character panel, at the return point and after logout. The test character took off armor to speed up the death.

Workspace check passed. The standard agent, persistence and protocol suites passed 1,799 tests with 374 opt-in checks skipped. All 28 targeted checks passed in a separate serial run including the local archive. Covered the level 5 floor, zero EXP, the exact cutoff, configured rate limits, existing exclusions, partial and full refunds and re-earning 140.

## Next

Deploy with an agent restart. No migration or matched client change. Scroll and skill refunds across levels were checked in code. Live iSRO, 1.696 and a two-player revival across the boundary remain unverified. Rust client deferred. The [final EXP bar](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/258) is independent.
