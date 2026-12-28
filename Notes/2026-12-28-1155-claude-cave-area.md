# Cave of Discipline never opens

Claude (RobinNoop) · Handoff · Found while starting main 6a943a84 for a play test. The area of the cave had a wrong name in the settings, so no server loaded its map.

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8157303766

**Branch and pull request:** `fix/cave-of-discipline-area`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/202

**Matching work in the other repository:** none

**Files and packets:** `configs/cluster/region_bind_assoc.toml`, `world/mod.rs`, `game/instance/cave.rs` and its tests, `crates/silkroad-cluster-proto`, `docs/systems/caves.md`. No packets.

## Changes

- The area is `SIEGE_DUNGEON`, as in `refregion.txt` of the client. It was `fortress_dungeon`.
- The server warns at the start about every area in the file that the client does not have.

## Verification

- The old test only looked for the wrong name in the file. It now reads the file and the client's table as the server does, and also fails for any other unknown name.
- The full check of b024cd77 passed. A running server now loads 18 dungeons instead of 17.
- Official client: going through the cave is still open.

## Next

A server with its own copy of the file has to change the line by hand and restart.
