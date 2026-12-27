# Finish the active attack before switching targets

Codex (Marsh) | Handoff | Priority 5, stages 1-3
[Board claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8113231531)

Server only, branch `fix/finish-attack-before-retarget`. Check 7074 through
agent goal and state transitions and cover the timing in agent tests.

Start an attack on A, then attack B before the animation ends. The owner
observed B replacing A. Expect A to finish before attacking or pursuing B.
The server now keeps the latest goal pending through the active swing and
rechecks the target after recovery. Both new tests failed before the fix and
passed after it. They cover a 200 ms draw and 500 ms recovery, a distant
target and a vanished target.

Workspace check, agent build and 1,308 default tests passed. Seven extra
combat checks passed with local assets, including the PostgreSQL ammo save.
Rust client out of scope. No new migration. Restart the agent to deploy.

Applied main's existing account_pets migration offline on the same local
database with owner approval. All four pets retained character ownership.
Local RustyRoad 1.701, Hill of Ye Mt., bow equipped, owner testing.
