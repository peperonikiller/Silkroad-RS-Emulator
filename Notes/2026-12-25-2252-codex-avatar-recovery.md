# Apply recovery bonuses from worn avatars

Codex · In progress · Priority 1, stages 1–3. Check HP and MP recovery granted by avatar options.

**Branch** `fix/avatar-recovery-bonuses` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8084939243)

**Matching client work** None. Server only.

**Files and packets** Agent alchemy/stones/stats.rs, natural_recovery.rs, recovery and avatar tests, docs. Reuse 3057.

## Verification

Compare passive gains from the same depleted HP and MP pool with avatar recovery options in the bag, equipped and after reconnecting on local 1.696. Check each stat separately, removal, stacking and the existing pause conditions. Rust client outside owner scope.
