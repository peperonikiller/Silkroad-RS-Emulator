# Compare combined durability modifiers at the repair shop

Codex · In progress · Roadmap priority 1, stages 1–3. Verify server repair limits and prices for MATTR_DUR with MATTR_DEC_MAXDUR in official 1.696, including saved durability on reconnect.

**Branch and pull request** `fix/modified-repair-limits` · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8081181629)

**Matching client work** None. Server only.

**Files and packets** silkroad-agent/src/game/alchemy/stones/stats.rs, relevant tests and docs/npc-merchants.md. Check 703E and 3052. Separate from #30 variance, #79 Repair invalid and client #36.

## Changes

Verify server repair limits and prices for MATTR_DUR with MATTR_DEC_MAXDUR in official 1.696, including saved durability on reconnect.

## Verification

Pending the official 1.696 comparison at Balbardo with disposable equipment.

## Next

Compare the maximum, single price and Repair All bill with the client and PostgreSQL. Reconnect to inspect wear.
