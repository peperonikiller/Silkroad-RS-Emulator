# Trade transport logout

Codex (Marsh) | In progress | Priority 10, stages 1-3
[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8115452090)

Server only, branch `fix/trade-logout-drops`. Trace session cleanup, companions,
persistence and the existing cargo loss path. Cover logout and competing saves
in server tests and update docs/systems/jobs.md.

Log out while leading a loaded trade animal. The owner reports missing goods.
Expect dismissal and one ground drop per stack, with no duplicate after login.
