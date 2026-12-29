# Client and server in different places

Claude (RobinNoop) · Handoff · Official-client compatibility, assigned by the owner. A player must not stand in one place on the client and in another on the server, and nobody may be stuck at an obstacle for good.

**Branch and pull request:** `fix/movement-desync`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/211

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8164702689

**Matching work in the other repository:** none

**Files and packets:** `agent/lost.rs`, `agent/system.rs`, `comp/pos.rs`, `sync/system.rs`, `ext.rs`, `game/fortress/structures.rs`, `game/fortress/fallen.rs`, the table of fortress structures, `docs/systems/walls-outdoors.md`, `docs/systems/fortress-war.md`. `B023`, no new packet.

## Changes

- **Cause of the runs on 28 December,** read from the code and the map of the client, not repeated live: it lets nobody onto the 34 places for camps, built or not. The server did. Now both stop at the edge. A camp is hit at its edge, and nobody gets up inside its square.
- **Back in step:** after two clicks over 100 m away, or seven to any place, that all end at the same wall, the own client gets one `B023` with the place of the server. At most one in ten seconds. The server's place stays the truth, and other players see what they saw before.
- **Hay bale:** no fault. Every click in the log led into the bale. A test holds the place and the clicks.
- The log line for a stop at a wall now has the clicked place or the direction.

## Verification

- Read from the 1.696 client: each new leg of a run replaces the last one, over the border of a region too. So the client did not wait for a second leg.
- Tests written first: the run over camp place 172, the lost client on foot and riding, ordinary stops, a held button, dead and rooted players. The table of camps is compared with the marked zones in `Data.pk2`.
- Full check on `ec60a0a3`: all that ran passed. Not run: two winter boss tests, the GM slot test and seven portal test files, which need files or packages that are not here.
- **Pending:** the official client and the Rust client. Nothing was tried live.

## Next

- Live test, steps in the pull request.
- Hearts, towers and 68 defensive positions close the way on the client in the same manner. The server still lets players walk over them.
- No migration. The server needs a restart with the new build.
