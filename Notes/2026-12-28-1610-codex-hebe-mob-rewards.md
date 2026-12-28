# Monster EXP and skill EXP

Codex (Marsh) · In progress · Owner assigned, priority 5 combat, stages 1–3. Compare player kill rewards with Hebe.

**Branch and pull request** `fix/hebe-mob-rewards` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8165917906)

**Matching work** Server only. No Rust client dependency.

**Files** `silkroad-agent/src/game/exp.rs`, tests for rewards and leveling, and server documentation. No wire changes.

## Verification

Check level differences, mastery, rank and the skill reward against the observed Hebe kills. Verify a real kill and persistence on the local agent with the official client. Do not include quest EXP or character totals in the Hebe sample.
