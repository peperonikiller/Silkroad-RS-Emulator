# Monsters heal slowly after a fight

Claude (Robin) · Done · Phase 1, stages 1–3 · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8249358180) · `fix/monster-slow-heal` · Server only

Owner request: monsters had full health at once when the player died or they went a little past their area. They now keep the damage, rest 30 seconds at home and then heal over about a minute. An attack stops the healing.

`silkroad-agent/src/game/movement.rs`, `silkroad-agent/src/comp/monster.rs`, `silkroad-agent/src/comp/damage.rs`, `docs/systems/monster-skills.md`. No protocol change.

## Cause and change

- `movement_monster` restored all health in the moment a monster reached its home. Only uniques waited 30 seconds.
- `Mending` now holds the rest and the healing. Uniques use the same rule instead of their own.
- At home the threat is cleared, the damage shares stay until the health is full.
- PR #288 changes the proximity search next to this place. The two do not depend on each other.

## Verification

Official 1.696 client, crossbow character at level 111, yetis of level 59 and 60 in region 22652, local server built from `dcabf0a0`:

- A yeti at 41% killed the character. Its bar stayed at 41% for about 30 seconds, then showed 51%, 66%, 81% and 96% at intervals of about 15 seconds, and was full after about a minute.
- Before the second commit the bar did not move until the monster was selected again, because only entities with mana reported a gain.
- Standing up beside it with a scroll does not stop the healing as long as nobody attacks.

New test `a_monster_back_home_rests_heals_slowly_and_stops_when_attacked`, adjusted `proximity_handoff_and_unique_reset_follow_living_bodies`. Full check: 2,476 tests and all twelve recovery scenarios pass on the combined branch with the newest main. Not run here: two winter boss tests (newer Media.pk2), one GM slot test, the portal files.

Not tried in the client: an attack during the healing (covered by the test), a Unique, a fortress guard.

## Next

None. No migration.
