# Compare combined durability modifiers at the repair shop

Codex · Handoff · Roadmap priority 1, stages 1–3. Verify server repair limits and prices for MATTR_DUR with MATTR_DEC_MAXDUR in official 1.696, including saved durability on reconnect.

**Branch and pull request** `fix/modified-repair-limits` · [Draft #85](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/85) · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8081181629)

**Matching client work** None. Server only.

**Files and packets** silkroad-agent/src/game/alchemy/stones/stats.rs, stones/tests.rs, inventory.rs tests and docs/npc-merchants.md. Check 703E and 3052. Includes merged #79 from main. No Rust client changes.

## Changes

Apply the combined durability percentage to the rolled maximum, truncate the signed change toward zero, then add it to the original maximum. This matches the official 1.696 tooltips for positive and negative adjustments and preserves the existing caps and Repair invalid rules. The same maximum drives repair charges, 3052 updates and the full-condition value on login.

## Verification

On cb3ff4c at Balbardo in 1.696, start a disposable level 95 character with 9,832 gold and five +2 Sagittarius Long Swords (10775, variance zero, 7 durability). Compare a 20% bonus, a 15% penalty, both together, a 20% penalty with a 20% bonus and an ordinary sword. The client showed maxima of 56, 40, 49, 47 and 47. The single repair of the penalty-only sword quoted 163 gold, charged 162 and left 39/40 while PostgreSQL stored full durability. Repair All quoted 682 for the remainder, took 678 and still left that sword one point short. The 39/40 tooltip persisted after a fresh login.

On 05e25c7, repeat the five swords and add five more damaged ones with −10%, +10%, +20%/−10%, +10%/−15% and +20%/−12%. Include an intact control with variance 95 and a 15% penalty. The 1.696 client showed that control at 60/60 with no charge. Repairing slot 35 cost the quoted 163, left 9,669 gold and restored 40/40. Repair All then quoted and deducted 1,520 for the other nine damaged swords. The +10%/−15% sword reached 45/45. A repeat left 8,149 gold. PostgreSQL showed eleven full-condition rows with their original upgrades, options and variance. A fresh official launch and login confirmed 40/40 and 45/45 on the penalty-only and mixed swords, the same wallet and the same eleven saved rows.

The new rounding regression failed at 39 instead of 40 on main 5744592. The locked workspace check and agent, persistence, protocol and data suites passed on the fix (925 passed, 130 ignored). All 37 focused tests passed with 1.696 Media and disposable PostgreSQL, including the one-gold-short rejection, duplicate repair, Repair invalid, Honor and rollback cases. Server only. No Rust client changes or tests.

## Next

Restart the updated agent. No migration or matched client revision. Live coverage used the Sagittarius Long Sword. Applying the same rounding to other models is inferred from the shared modifier calculation. The Rust client’s separate calculation remains outside this server-only change.
