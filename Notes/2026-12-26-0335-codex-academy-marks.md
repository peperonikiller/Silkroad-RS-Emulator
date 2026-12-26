# Academy roster rank marks

Codex · Done · Priority 11. Unranked Guardian display uses the existing star.

[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8089846485) · `fix/academy-rank-marks` on bb51993

[Server PR #106](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/106) · `fix/academy-rank-marks` into `main`

## Changes

The dedicated Guardian row requests the academy honor grade. A fresh official client still showed a white square with a seventh general member texture installed. Observed a request for honor icon 0, absent from both packs. See [Academy](../docs/systems/academy.md#member-list-icons-in-isro-1696).

Server game/academy/{ranking,publish,tests} and protocol comments. B470, 3C81, 3C80 and B47D use the existing star for unranked Guardians. Keep actual place 0 and all rank thresholds, points and buffs unchanged.

## Verification

Removed the ineffective local texture addition. Verified all 29,292 original entries against the pre-removal contents and restored the original pack size. Added founding, sign-in, matching and grade-loss checks. Passed 935 agent and 191 protocol tests, plus the Academy database test on disposable PostgreSQL 16.

## Result

Deployed agent 204793a after the 60, 30 and 15 second warnings. Verified healthy and accepting logins. On a fresh official 1.696 sign-in, the client loaded com_honor_level_5.ddj and the owner confirmed the gold star beside the Guardian name. The star is a local display choice for unranked Guardians. Ranked thresholds and loss of rank were covered by automated tests.
