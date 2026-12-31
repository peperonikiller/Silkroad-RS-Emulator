# Wearing job equipment, and arrows and bolts that reload

Claude (Robin) · In progress · Phase 1, stages 1 to 3, assigned by the owner. Hunters and thieves can wear the job equipment they craft. Arrows and bolts follow from the bag when the equipped ones run out, reported by the owner.

**Branch and pull request:** `feature/job-equipment`

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8245292693

**Matching work in the other repository:** none

**Files and packets:** `crates/silkroad-definitions/src/inventory.rs`, `crates/silkroad-game-base/src/inventory.rs`, `crates/silkroad-protocol/src/{inventory,jobs}.rs`, `silkroad-agent/src/game/jobs/{gear,store,commands}.rs`, `game/combat_stats.rs`, `game/inventory.rs`, `login/charselect.rs`, `game/attack.rs`, `agent/system.rs`. 7034 and B034 operations 2F and 30, the job list of 3013, B533 code 9015. 3201 followed by B034 operation 00 for the reload.

## Changes

- The two operations were unknown to the server, so crafted gear could not be put on. They now work for all 900 pieces.
- Worn pieces are saved in slots 242 to 252 of `character_items`. The bag may now end at 241 instead of 252. The client knows no bag slot above 119.
- Leaving the job is refused while a character of the account wears a piece.
- The server left reserve ammunition in the bag on purpose, because the client has no reload request. It now moves the next stack to slot 7 itself. Rule: `docs/equipment-moves.md`, "Weapons, shields and the last shot".

Rules, layouts and what is a local reading: `docs/systems/jobs.md`, "Job equipment".

## Verification

Pending.

## Next

Pending. No migration.
