# Verify the final Honor repair charge

Codex · In progress · Roadmap priority 1, stages 1–3. Compare the last displayed Honor repair with actual charge use, durability and gold in iSRO 1.696. Fix any discrepancy on the Rust server.

**Branch and pull request** `fix/honor-repair-count` · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8080496033)

**Matching client work** None. Server only.

**Files and packets** silkroad-agent/src/game/inventory.rs, alchemy/stones.rs, tests and docs/npc-merchants.md. NPC repairs 703E and portable hammer 704C. Separate from #79 Repair invalid, #82 resale and client #37.

## Changes

Honor repair limits store one more than the displayed charge count. Allow an ordinary repair when the option is absent. A stored 2 falls to 1 on the final repair. Keep that exhausted option on the weapon and skip it on later repairs, including Repair All and portable hammers. The existing transaction saves the option, wear and wallet together.

## Verification

On server cb3ff4c at Balbardo, a disposable level 95 character had 100,000 gold and three +2 Dame Blades (23388) at 7/78 durability, variance zero. Slot 36 had MATTR_REPAIR 241 stored as 2 (one displayed repair), slot 37 had no option, and slot 38 stored 1 (zero displayed repairs). All other gear was intact. The official 1.696 client quoted 3,179 each for 36 and 37 and blocked 38. The server rejected a single repair of 37 with error 3. Repair All charged the quoted 6,358 but repaired 36 and 38, erased the limit on 38 and left 37 damaged.

## Next

Compare one displayed repair, zero displayed repairs and an absent option. Check the client and PostgreSQL after reconnecting.
