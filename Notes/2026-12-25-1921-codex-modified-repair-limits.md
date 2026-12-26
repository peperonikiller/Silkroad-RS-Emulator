# Compare combined durability modifiers at the repair shop

Codex · In progress · Roadmap priority 1, stages 1–3. Verify server repair limits and prices for MATTR_DUR with MATTR_DEC_MAXDUR in official 1.696, including saved durability on reconnect.

**Branch and pull request** `fix/modified-repair-limits` · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8081181629)

**Matching client work** None. Server only.

**Files and packets** silkroad-agent/src/game/alchemy/stones/stats.rs, stones/tests.rs, inventory.rs tests and docs/npc-merchants.md. Check 703E and 3052. Includes merged #79 from main. No Rust client changes.

## Changes

Apply the combined durability percentage to the rolled maximum, truncate the signed change toward zero, then add it to the original maximum. This matches the official 1.696 tooltips for positive and negative adjustments and preserves the existing caps and Repair invalid rules. The same maximum drives repair charges, 3052 updates and the full-condition value on login.

## Verification

On cb3ff4c at Balbardo in 1.696, start a disposable level 95 character with 9,832 gold and five +2 Sagittarius Long Swords (10775, variance zero, 7 durability). Compare a 20% bonus, a 15% penalty, both together, a 20% penalty with a 20% bonus and an ordinary sword. The client showed maxima of 56, 40, 49, 47 and 47. The single repair of the penalty-only sword quoted 163 gold, charged 162 and left 39/40 while PostgreSQL stored full durability. Repair All quoted 682 for the remainder, took 678 and still left that sword one point short. The 39/40 tooltip persisted after a fresh login.

## Next

Compare the maximum, single price and Repair All bill with the client and PostgreSQL. Reconnect to inspect wear.
