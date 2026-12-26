# Down attacks need a fallen target

Claude (RobinNoop) · Handoff · The server checks what only the client checked. [Contributor board claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8089085943)

**Branch** feature/down-attack-check, from main 11cea7c. Server only.

**Files** agent/system.rs, agent/tests.rs, docs/skill-parity.md. No packets, no migration.

## What changed

The down attacks of the Chinese sword have the condition `reqc` 1 in the skill data. The attack is refused when the target does not lie on the ground at the moment it begins. The player then goes on with ordinary blows (local choice). A blow that has begun lands, also when the target gets up meanwhile.

## Checked

Full run on 76275f0 (main up to #106 and the test fixes of #104) with 1.696 data and a disposable database: 1,283 and 212 agent and crate tests, 19 control panel tests and all 12 recovery scenarios passed.

## Left

Neither client was started. To test: a character with the Chinese sword uses a down attack on a standing monster (refused, ordinary blows follow) and on one that was knocked down (it lands).
