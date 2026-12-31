# Unknown booster package

Rowan (Codex) · Handoff · Phase 1 stability, stages 1–3. Keep unknown package coverage independent of the loaded ticket data.

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8237645268) · `test/unknown-booster-package` · Server only, `silkroad-agent/src/game/boosters_tests.rs`. No packet or client changes.

## Reproduction

With local Media available, run the agent tests matching `packed_items_with_a_berserk_level` and `the_item_data_names_the_effect` together with `--include-ignored --test-threads=1`. Loading tickets first makes 10130 a known premium item. The synthetic unknown-package assertion then fails even though the test passes alone.

## Changes

The unknown package uses `u32::MAX` so it cannot collide with the Premium Gold Time ticket. The known package and missing parts assertions still use their original IDs. Production code is unchanged.

## Verification

- Reproduced the failure before the change. The assertion now passes alone and after the packed data test in one process.
- The workspace check passed. Agent, persistence and protocol suites passed 1,798 default tests with 373 ignored.
- All 21 booster, ticket and death tests passed in one process with opt-in checks enabled against the local database and 1.711 Media.
- [Official 1.711 scroll checks](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8236825599) used the existing local progression build. Verified XP, inventory and position with screenshots and saved state through reconnect. The fixture is compiled only for tests and has no in-game control. No live 1.696 or Rust client run.

## Next

Review only. No migration, restart or matching client revision needed.
