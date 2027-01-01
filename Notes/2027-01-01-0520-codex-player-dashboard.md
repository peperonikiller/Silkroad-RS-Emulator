# Player account dashboard

Codex (Pep) · Done · Owner-assigned website priority · feat/player-dashboard

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8279826261)

[PR #323](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/323)

## Changes

Shared navigation for Characters, Account settings, Botting and the Item Mall in tools/smc/community. No gameplay or packet changes.

## Verification

- Based on server main 4a1194b4. Open /#account, select a character, switch to Account settings or /#botting, then open the Item Mall and switch currencies. Character details use /#account/<id> and existing /#botting/<id> links still open the selected controls.
- SMC and community tests passed 88 checks, with 15 environment-dependent skips. Edge checks from 320 to 1440 px covered direct sign-in, character switching, empty and unavailable characters, profile save, bot controls, preferences, shop filtering, purchase cancellation, mobile layouts and Arabic direction with synthetic data. Admin dashboard regression checks passed.
- Verified public website navigation with the candidate scripts and running host. Read-only database schema checks passed. Guest requests for characters, bot controls and the mall returned 401. No live account changes, purchases or bot actions. No game protocol changes, migration, restart, official iSRO validation or Rust follow-up required.
- Installed the four approved website assets from 29f40754 after backing up the old versions. All four HTTPS responses matched the release. Public navigation, guest restrictions and player navigation using live assets with synthetic account responses passed. No restart.
