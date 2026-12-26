# Academy roster rank marks

Codex · Handoff · Priority 11. Unranked Guardian display uses the existing star.

[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8089846485) · `fix/academy-rank-marks` on bb51993

## Changes

The dedicated Guardian row requests the academy honor grade. A fresh official client still showed a white square with a seventh general member texture installed. Observed a request for honor icon 0, absent from both packs. See [Academy](../docs/systems/academy.md#member-list-icons-in-isro-1696).

Server game/academy/{ranking,publish,tests} and protocol comments. B470, 3C81, 3C80 and B47D use the existing star for unranked Guardians. Keep actual place 0 and all rank thresholds, points and buffs unchanged.

## Verification

Removed the ineffective local texture addition. Verified all 29,292 original entries against the pre-removal contents and restored the original pack size. Added founding, sign-in, matching and grade-loss checks. Passed 935 agent and 191 protocol tests, plus the Academy database test on disposable PostgreSQL 16.

## Next

Check the first Guardian row after a fresh official sign-in. The star is a local display choice for unranked Guardians.
