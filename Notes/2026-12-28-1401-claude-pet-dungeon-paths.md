# Pets walk around walls in dungeons

Claude (RobinNoop) · Handoff · Assigned by the owner as the next open server gap ("not built" list of `docs/systems/caves.md`). Pets in dungeons walked in a straight line and crossed the corners of walls.

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8161099718

**Branch and pull request:** `fix/pet-dungeon-paths`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/204 (draft)

**Matching work in the other repository:** none

**Files and packets:** `game/companions` (`way.rs` new, `world.rs`, `combat.rs`, `fellow/battle.rs`, `show.rs`), `ext.rs`, `game/free_pvp.rs`, `game/visibility.rs`, `crates/silkroad-protocol/src/spawn.rs`, docs/systems caves, companions and free-pvp. Existing `B021` and `3015`/`3019`, no layout changes.

## Changes

- In a dungeon a pet goes to its owner, a target or a drop in straight legs that are free of walls, with the routing that monsters use (`Navmesh::layer_waypoint`). A leg keeps 2 units from the end of a wall, because grazing one sent a pet back and forth in a test. Its height follows the floor.
- Without a way: a follower appears beside its owner after 2 seconds, a target or a drop is given up at once. No pickup through a wall or a floor.
- All pets together make at most 2 path searches in one frame.
- The countdown byte in the spawn of a player holds the seconds left of a free PvP countdown. The client passes it to the same setter as `3041`.
- Unchanged: pets outdoors, player movement, monsters, web hunts and convoys. `ext.rs` only gains two functions for pets.

## Verification

- The full check of 00b525ec passed (1848 and 353 tests, plus the runtime fixtures). Not run: two seasonal tests that need a newer Media.pk2, one that needs a prepared GM character, 7 portal test files without npm packages.
- Real caves (`way_tests::pets_in_the_real_caves_stay_out_of_the_walls`, needs both packs): 200 pets, no step through a wall. Median frame 2 ms, worst 21 ms in a test build. 51 of the 200 found no way and were placed beside their owner.
- Official client and Rust client: not tested.

## Next

- Try it with the official client, steps 2 and 3 in `docs/systems/caves.md` and step 2 in `docs/systems/free-pvp.md`.
- No migration. The agent needs a restart with this build.
