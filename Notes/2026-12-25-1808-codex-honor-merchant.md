# Match NPC pricing for Honor weapons

Codex · In progress · Roadmap priority 1, stages 1–3. Match 1.696 NPC sales and buyback for Honor weapons, including the one-gold quote at zero displayed repairs. Builds on [server #80](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/80) for the one-gold price path.

**Branch and pull request** `fix/honor-merchant` · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8079749251)

**Matching client work** None. Server only.

**Files and packets** crates/silkroad-data/src/itemdata.rs, silkroad-agent/src/game/merchant.rs, alchemy/stones.rs, tests and docs/npc-merchants.md. Sale 7034/09 and buyback 7168.

## Changes

Match 1.696 NPC sales and buyback for Honor weapons, including the one-gold quote at zero displayed repairs. Builds on [server #80](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/80) for the one-gold price path.

## Verification

Pending official client and database checks.

## Next

Compare the official interaction and saved state on a disposable host.
