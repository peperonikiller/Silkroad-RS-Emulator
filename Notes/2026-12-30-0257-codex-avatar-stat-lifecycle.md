# Avatar STR across equipment changes

Codex (Marsh) · Handoff · Priority 1, stages 1–3. Verify the blacksmith STR option through equip, removal and reconnect.

**Branch** `test/avatar-stat-lifecycle` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8215667043) · [PR #249](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/249)

## Changes

The regression in `silkroad-agent/src/game/avatar_options_tests.rs` runs the blacksmith grant, dress moves and stat calculation together with local Media.pk2 tables. The existing server applied STR once while worn. No runtime or protocol change was needed. Updated `docs/systems/avatar-options.md` and `docs/systems/avatars.md` with the live results.

## Verification

- Official 1.711, local server and existing database. Follow the [dress STR check](../docs/systems/avatar-options.md#dress-str-in-the-official-1711-client) at Balbardo. Verified with keyboard, mouse, screenshots and saved rows. Slot 17 gave 60 STR and 1,298 max HP. Equipping in slot 14 gave 61 and 1,320. Removal reversed both. Re-equipping and logging back in restored the robe and the same bonus. One option, unchanged base stats and 100,000 gold throughout after the grant.
- Offline locked agent build and workspace check passed with warnings. Agent, protocol and agent persistence library and binary tests passed (1,794 passed, 373 ignored).
- Set `SILKROAD_MEDIA_PK2` to the local archive and run `cargo test --offline --locked -p silkroad-agent --bin silkroad-agent -- game::avatar --include-ignored --test-threads=1`. All 14 passed.

## Next

Repeat on official 1.696. Manual placement in the Avatar panel worked on 1.711. A right-click attempt did not establish a move, so the shortcut remains unverified. Rust client work is deferred by owner request. No migration, restart or matching client revision required.
