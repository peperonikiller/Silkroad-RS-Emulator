# Verify the final Honor repair charge

Codex · In progress · Roadmap priority 1, stages 1–3. Compare the last displayed Honor repair with actual charge use, durability and gold in iSRO 1.696. Fix any discrepancy on the Rust server.

**Branch and pull request** `fix/honor-repair-count` · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8080496033)

**Matching client work** None. Server only.

**Files and packets** silkroad-agent/src/game/inventory.rs, alchemy/stones.rs, alchemy/stones/catalog.rs, tests and docs/npc-merchants.md. NPC repairs 704C and portable hammer. Separate from #79 Repair invalid, #82 resale and client #37.

## Changes

Compare the last displayed Honor repair with actual charge use, durability and gold in iSRO 1.696. Fix any discrepancy on the Rust server.

## Verification

Pending the live 1.696 comparison with a disposable character at Balbardo.

## Next

Compare one displayed repair, zero displayed repairs and an absent option. Check the client and PostgreSQL after reconnecting.
