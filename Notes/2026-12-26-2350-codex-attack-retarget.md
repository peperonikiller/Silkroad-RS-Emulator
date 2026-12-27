# Finish the active attack before switching targets

Codex (Marsh) ? In progress ? Priority 5, stages 1?3
[Board claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8113231531)

Server only, branch `fix/finish-attack-before-retarget`. Check 7074 through
agent goal and state transitions and cover the timing in agent tests.

Start an attack on A, then attack B before the animation ends. The owner
observed B replacing A. Expect A to finish before attacking or pursuing B.
Local verification pending. Rust client out of scope.
