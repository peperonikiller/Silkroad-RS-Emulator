# Integrate the client messages in PR 193

Codex (Pep) · Handoff · Owner-assigned integration for priorities 5, 12 and 14.

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8149023533) · [Server PR #193](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/193) · `fix/client-message-gaps`

## Changes

Merge main at `cee31663` into `7a9616d1`. Keep gathering, treasure boxes and announcements in `silkroad-agent/src/game/mod.rs`. Reconcile the Fellow PvP rules and the three remaining requests in `docs/systems/fellow-pets.md` and `docs/systems/request-identification.md`. No new packet layouts or Rust client source changes.

## Verification

Combined tree passed workspace check and agent build, 1,662 standard tests, 26 isolated database and game tests, 4 dungeon tests, 2 schedule tests and 359 paired NVIDIA client tests. Verified the staff command migration on a schema copy. Other ignored tests and an official client walkthrough remain pending. Deployment follows merge.
