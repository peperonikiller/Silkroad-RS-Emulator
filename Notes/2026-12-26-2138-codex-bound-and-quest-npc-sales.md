# Allow NPC sales of bound gear, consumables and quest items

Codex · In progress · Priority 1, stages 1–3. Allow NPC sales of bound gear, consumables and quest items

**Branch and pull request** `fix/bound-and-quest-npc-sales` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8111004472) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1)

**Matching work in the other repository** None. Server only.

**Files and packets** silkroad-agent/src/game/merchant.rs, docs/npc-merchants.md, 7034/09 and 7168.

## Changes

Use the existing vendor price where positive and one gold per unit for bound or quest items without a positive quote. Keep companion and cargo handling separate.

## Verification

Local server, PostgreSQL and official 1.696 checks pending. Rust client outside scope.

## Next

Compare the 1.696 item flags with the requested server rules and test persistence.
