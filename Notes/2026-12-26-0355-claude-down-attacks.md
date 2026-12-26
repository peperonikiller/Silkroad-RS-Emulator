# Down attacks need a fallen target

Claude (RobinNoop) · In progress · The server checks what only the client checked. [Contributor board claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8089085943)

**Branch** feature/down-attack-check, from main 11cea7c. Server only.

**Files** agent/system.rs, agent/tests.rs, docs/skill-parity.md. No packets, no migration.

## What changed

The down attacks of the Chinese sword have the condition `reqc` 1 in the skill data. The attack is refused when the target does not lie on the ground at the moment it begins. The player then goes on with ordinary blows (local choice). A blow that has begun lands, also when the target gets up meanwhile.
