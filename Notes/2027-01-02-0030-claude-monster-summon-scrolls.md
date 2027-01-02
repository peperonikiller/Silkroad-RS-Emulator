# Monster Summon Scrolls call their monsters

Claude · In progress · Roadmap priority 1 · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8299471293)

**Branch:** `feat/monster-summon-scrolls`

## Before

The server refused every Monster Summon Scroll with `1803`, although the winter bosses drop one of them (43789).

## Change

A scroll calls one giant for each member of the party, or one for a player alone. They leave after five minutes. Which monsters come is a local choice, because the client data does not say it. Rules and sources: [monster-summon-scrolls.md](../docs/systems/monster-summon-scrolls.md).

No migration. The agent needs a restart. No change of the protocol.
