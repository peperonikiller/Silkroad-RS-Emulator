# Job equipment, ammunition reload and a client crash at teleports

Claude (Robin) · Handoff · Phase 1, stages 1 to 3, assigned by the owner. Hunters and thieves can wear the job equipment they craft. Arrows and bolts follow from the bag when the equipped ones run out, reported by the owner.

**Branch and pull request:** `feature/job-equipment`

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8245292693

**Matching work in the other repository:** none

**Files and packets:** `crates/silkroad-definitions/src/inventory.rs`, `crates/silkroad-game-base/src/inventory.rs`, `crates/silkroad-protocol/src/{inventory,jobs}.rs`, `silkroad-agent/src/game/jobs/{gear,store,commands}.rs`, `game/combat_stats.rs`, `game/inventory.rs`, `login/charselect.rs`, `game/attack.rs`, `agent/system.rs`, `game/visibility.rs`, `game/recovery.rs`. 7034 and B034 operations 2F and 30, the job list of 3013, B533 code 9015. 3201 followed by B034 operation 00 for the reload. Group despawn before 34B5.

## Changes

- The two operations were unknown to the server, so crafted gear could not be put on. They now work for all 900 pieces.
- Worn pieces are saved in slots 242 to 252 of `character_items`. The bag may now end at 241 instead of 252. The client knows no bag slot above 119.
- Leaving the job is refused while a character of the account wears a piece.
- The server left reserve ammunition in the bag on purpose, because the client has no reload request. It now moves the next stack to slot 7 itself. Rule: `docs/equipment-moves.md`, "Weapons, shields and the last shot".
- The official client could crash when a teleport began. A dump of the owner's client from 31 December, 00:39, shows it: `C0000005` at `009DC90A`, reading offset 380 of nothing, while it handled `34B5`. The client deletes its characters one by one (`00D35980`) and first plays the rest of an unfinished attack of each (`006D5440`, `00A222A0`). `0085B260` then asks for the own character (`019E25A0`), which is already gone. The server now takes the players and monsters in view off the client with an ordinary despawn right before `34B5`, for gates, scrolls and resurrection. Attack pets are left out, because their owner is not known at that point.

Rules, layouts and what is a local reading: `docs/systems/jobs.md`, "Job equipment".

## Verification

- Unit, packed data and database tests for the gear, the reload and the despawn before a teleport. The full check result is in the pull request.
- Official 1.696 client on the local server, build of `7ca5083d`: a hunter put a weapon, a hat and a ring on in the job page of the inventory and took the ring off again. Weapon and hat were still worn after signing in again. With two bolts equipped and 77 in the bag, the last shot moved the 77 to the equipped slot by itself, and the next shot used one of them.
- `game::loot::test::packed_monster_equipment_pickup_preserves_rolls` already failed on main: since the reference drop tables a monster can drop more than one piece of gear. The test now allows that.
- Not tried in the client: a teleport while somebody nearby attacks in several hits. The crash itself could not be produced on purpose.

## Next

Merge. No migration, but a server without this change cannot load a character with job equipment in slots 242 to 252.
