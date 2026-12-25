# Match NPC resale and buyback for repair-invalid weapons

Codex · In progress · Roadmap priority 1, stages 1–3. Compare the 1.696 one-gold quote for an item with MATTR_NOT_REPARABLE with the server credit and buyback charge. Separate from repair eligibility in #79.

**Branch and pull request** `fix/restricted-resale` · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8079318694)

**Matching client work** None. Server only.

**Files and packets** silkroad-agent/src/game/merchant.rs, alchemy/stones.rs, merchant tests and docs/npc-merchants.md. Sale 7034/09 and buyback 7168.

## Changes

Compare the 1.696 one-gold quote for an item with MATTR_NOT_REPARABLE with the server credit and buyback charge. Separate from repair eligibility in #79.

## Verification

Pending official client and database checks.

## Next

Compare the official interaction and saved state on a disposable host.
