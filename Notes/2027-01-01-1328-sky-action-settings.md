# Persistent action slots and automatic care

Sky · Handoff · Owner assignment, roadmap 1, server verification. Apply the January client measurements and verify unchanged pet settings.

**Branch and pull request** `docs/sky-action-settings` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8287973049)

**Matching work** Client fix/sky-action-settings and server docs/sky-action-settings

**Files and packets** Client action bar and recovery settings, server docs/auto-potion.md, 7156 and 7554

## Changes

Companion to [client #252](https://github.com/peperonikiller/Silkroad-Rust-Client/pull/252). Record byte offsets, example character rows, the separate master switch, unchanged pet bytes and grouped action shortcut IDs. Distinguish the measured character settings from the unverified order of pet rows. No runtime changes.

## Verification

Checked against January 1.696 actbar measurements and protocol definitions. shared_hotbar_round_trip and potion_settings_database_round_trip passed on an isolated cluster with 102 migrations. The test binary used 94cbb930 plus an input test. Server main caabaaa2 differs only in unrelated admin files.

## Next

No migration or restart. A live retest of client #252 remains with Claude.
