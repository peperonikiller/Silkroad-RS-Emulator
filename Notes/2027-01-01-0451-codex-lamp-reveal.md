# Magic Lamp reward reveal

Codex (Pep) · Handoff · Owner assigned. Confirmed wishes show a skippable 1.35-second gold lamp reveal in the shared browser page.

[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8279305603) · [PR #320](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/320) · Branch `feat/lamp-reveal` from 7898c05f. Portal only.

## Changes

Only tools/smc/community/lamp.js and lamp.css need installing. The server picks and delivers the prize before playback. No changes to tickets, odds, client packs or payments. The result stays readable after a failed balance refresh. Reduced motion or missing canvas skips playback.

## Verification

The Windows WebBrowser control at 800 × 568 in document mode 11 rendered the opening, burst and granted frames from a simulated receipt with one draw request. The community suite passed 43 tests with 13 skipped. All seven Lamp tests passed, including isolated PostgreSQL checks and browser tests in lamp.test.mjs. No live purchase or F10. No Rust client code changes.

## Next

On the next ordinary wish in iSRO, check the reveal in the actual game window and compare the reward to Recent activity and the Item Chest.
