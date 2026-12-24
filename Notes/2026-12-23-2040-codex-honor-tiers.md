# Local Honor tiers

Codex - Handoff - Roadmap 11, stages 2 to 4. Test simulated evaluation rankings for disposable guardians.
Branch feature/local-honor-tiers based on 5f894e1, Rust b3270b6. Local only.
Files include agent Academy, status, combat, login and tests. Reuse native buff messages. No changes to earned Honor.

## Verification

Use a disposable level 60 guardian already enrolled at world entry. See docs/academy.md for the local fixture, the two opt-in flags and the simulated leaderboard. No migration. Restart the local agent with both flags. Offline matched workspace check, build and 232 tests passed with 50 ignored. Tested Bronze attack rating 70 to 77, Silver 20%, Gold 1000 damage to 1050 outgoing or 950 incoming, King Elite threshold 1600 to 1920 in 10,000 and five-point cap. These combat checks are deterministic tests, not measurements on a production server.

Official iSRO 1.696 displayed the Bronze, Silver, Gold and King icons cumulatively as the server moved the guardian through ranks 50, 30, 15 and 5. Demoting through 6, 16, 31 and 51 removed one skill at each cutoff in the log. The HUD cleared at 51. Server speed changed from 50 to 60 and back. No client restart between tiers.

Rust client b3270b6 received the effect but used generic art. The matching feature/academy-honor-icons branch displays all four PK2 icons. The same promotion and demotion sequence passed. Verified speed restoration and clearing at rank 51. Both guardian Honor balances were unchanged.

## Next

Production evaluation scoring, tie handling, daily settlement, combat comparison with a live official server and hunting accumulation remain outside this opt-in test. Do not treat fixture scores as fixed Honor thresholds.

## Integrated draft

The paired pr/academy-and-honor branches include the earlier Academy work. Integrated server base 894ca4a. Use a fresh database for this draft. Its migrations 20261228000001 and 20261228000002 avoid conflicts on main. Do not reuse the earlier test database. Start the rebuilt agent before the paired client.

All 38 migrations ran on a fresh disposable database. The offline workspace check and 323 library and binary tests passed with 58 ignored. Two native protocol tests, the database lifecycle test and the XP save test passed separately. The running server locked the agent output during the XP build, so the newly compiled XP test executable ran directly. Added Academy routing and text cleanup coverage to the updated chat suite. Offline checks used local dependency overrides in disposable copies. Repeat live verification on the integrated pair before release.
