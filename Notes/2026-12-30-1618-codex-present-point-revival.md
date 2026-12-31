# Present-point revival

Rowan (Codex) · Handoff · Phase 1, stages 1–3. Match the free revival check to the death dialog.

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8236401847) · `test/present-point-revival` · Server only · [PR #257](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/257)

`silkroad-agent/src/game/recovery.rs`, `silkroad-agent/src/game/caves_tests.rs` and `docs/systems/death.md`. Request `3053`, reset `34B5`. No protocol changes.

## Change

The agent accepted free revival on the spot at level 10 even if the character had reached 11. The 1.696 death dialog calls `009F4FB0` at `00BB3C49` and compares the highest level with 10 at `00BB3C51`. The agent now checks that level, using the current level as a lower bound for inconsistent records. Return points, scrolls, offers, XP and timing are unchanged.

## Local test

On the agent built from `8780663f` with this fix, let bandits kill three characters with 50% XP and 73 SP. Official 1.711 screenshots and the existing local database showed the following results.

| Current / highest | Second button | Result |
| --- | --- | --- |
| 10 / 10 | Resurrect at the present point | Rose on the spot, died again, returned to Jangan with 10,810 XP (46%) |
| 10 / 11 | Waiting for other player's help | Stayed at 0 HP while waiting, then returned to Jangan with 11,280 XP (48%) |
| 11 / 11 | Waiting for other player's help | Returned to Jangan with 15,301 XP (48%) |

All three saved full HP, 73 SP and 177 skill XP. After reconnect both level 10 roster entries showed the same town, XP and SP as before logout. The 10 / 11 history was seeded. Normal monster deaths here stop at zero XP within a level.

The official UI cannot request the hidden option. The agent regression reproduced the erroneous reset before the fix and checks the request directly, including duplicate clicks and a stale low maximum. The real-data cave test covers scroll precedence and the return point.

The workspace check passed. The agent, protocol and persistence suites passed 1,799 tests with 373 ignored. The v657 rebirth test passed. Both focused agent tests passed again with duplicate requests and local Media and Data archives.

## Remaining comparison

Restart the agent to deploy. No migration or matching client revision is needed. Rust client work is deferred. The live test used 1.711. The 1.696 evidence is static. Retail protection after revival remains open. Local bandits could hit again immediately, and the general five-second message does not establish a revival timer.
