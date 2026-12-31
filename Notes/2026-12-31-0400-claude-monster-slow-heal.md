# Monsters heal slowly after a fight

Claude (Robin) · In progress · Phase 1, stages 1–3 · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8249358180) · `fix/monster-slow-heal` · Server only

Owner request: monsters had full health at once when the player died or they went a little past their area. They now keep the damage, rest 30 seconds at home and then heal over about a minute. An attack stops the healing.

`silkroad-agent/src/game/movement.rs`, `silkroad-agent/src/comp/monster.rs`, `silkroad-agent/src/comp/damage.rs`, `docs/systems/monster-skills.md`. No protocol change.

## Cause and change

- `movement_monster` restored all health in the moment a monster reached its home. Only uniques waited 30 seconds.
- `Mending` now holds the rest and the healing. Uniques use the same rule instead of their own.
- At home the threat is cleared, the damage shares stay until the health is full.
- PR #288 changes the proximity search next to this place. The two do not depend on each other.

## Verification

Pending.
