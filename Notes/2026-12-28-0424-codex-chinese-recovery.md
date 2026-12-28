# Chinese Recovery tab

Codex (Marsh) · Handoff · Owner-assigned Priority 5 combat and skills, stages 1–3.

[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8147155293) on `fix/chinese-recovery-tab` · [PR #197](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/197). Server only. No matched client revision required.

## Changes

In `silkroad-agent/conf/default.toml`, replace mastery 267, absent from the official data, with 276. Preserve elemental mastery 277 and its three secondary IDs. The spawn packet layout stays the same. Updated the tests in `src/config.rs`, `src/login/charselect.rs` and `src/game/two_player_skill_tests.rs` under `silkroad-agent`. See [skill parity](../docs/skill-parity.md) for reproduction steps.

## Verification

- Official 1.706 client on the local server. Before the change, Skills showed Weapon, Force and Job. After the agent restart, Recovery appeared between Force and Job. Raised Force Mastery from 0 to 2 in the UI and confirmed level 2 after reconnecting. Inspected all rows on a level 110 character provisioned with the eligible skills. Verified self-healing, healing a second logged-in player and physical and magical defense buffs.
- Locked agent suite passed with 1,194 passed and 310 ignored. Ran five asset-dependent checks separately, including the Recovery test. It learned all 297 eligible ranks across 47 books for 923,288 SP and checked the main effect of each highest eligible rank. Eleven further books require levels above the cap.
- Two-player server tests put a fallen player in the caster's party. All five targeted and two group revivals required consent and sent a world reset after acceptance. Calculated HP was 10–50% for targeted skills and 30% or 40% for group skills.
- The Rust client was outside the requested server-only scope.

## Deployment and remaining checks

Restart the agent. Replace 267 with 276 in any override of `game.masteries.chinese`. No database migration is required. Live party portrait selection and the revived player's final screen remain unverified. The client retry stopped rendering before a new party could be formed. To repeat, select a fallen party member through the portrait, cast, accept on the other client and confirm restored HP. The server checks cover the offer, acceptance, reset request and HP calculation. They do not simulate a completed client reload.
