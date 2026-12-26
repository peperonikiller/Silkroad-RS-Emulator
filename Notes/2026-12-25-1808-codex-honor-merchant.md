# Verify NPC pricing for Honor weapons

Codex · In progress · Roadmap priority 1, stages 1–3. Compare charged and exhausted Honor weapons in the active 1.696 shop with the server's NPC sale rules. Separate from option 65 and #80.

**Branch and pull request** `fix/honor-merchant` · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8079749251)

**Matching client work** None. Server only.

**Files and packets** crates/silkroad-data/src/itemdata.rs, silkroad-agent/src/game/merchant.rs, alchemy/stones.rs, tests and docs/npc-merchants.md. Sale 7034/09 and buyback 7168.

## Changes

Compare charged and exhausted Honor weapons in the active 1.696 shop with the server's NPC sale rules. Separate from option 65 and #80.

## Verification

Pending official client and database checks.

## Next

Compare the official interaction and saved state on a disposable host.
