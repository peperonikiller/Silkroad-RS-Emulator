# Client closes at a teleport in the berserk mode

Claude (RobinNoop) · Handoff · Official-client compatibility, assigned by the owner. The own client closed at every teleport in the berserk mode, and sometimes at sign-out.

**Branch and pull request:** `fix/berserk-teleport-crash`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/214

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8171525002

**Matching work in the other repository:** none in the source. The Rust client reads spawns with the shared crate, so build it from the same server revision.

**Files and packets:** `EntityState` in `crates/silkroad-protocol/src/world.rs` (`3013`, `3015`, `3019`), `game/hwan.rs`, tests, `docs/systems/test-arena.md`. `30BF` is unchanged.

## Changes

- **Cause:** a spawn has one byte for the body state. For the berserk mode the server wrote two, as in `30BF`. All that follows moved by one byte. The client (`009DF1F0`) then took `42`, the last byte of the speed 100.0, for the number of buffs, found no skill for the first one and read from address 0 (`009DF4F7`). Both dumps hold this count of 66 at buff 0.
- **Now:** one byte in every spawn. The way home, scrolls, gates, dungeons and revival all use the same message. So do the spawns that other players get, which had the same fault.
- **Remaining time:** the 60 seconds go on during the loading. If they end there, the end waits until the client has loaded. Before, that message was dropped, and the client would have kept the look.
- Signing out ends the mode, as before. The next sign-in shows an ordinary player.

## The closing at sign-out

Not changed. Two dumps, both within about a second of the end of the 2 seconds. No message was being read. The client clears its world, the own character is already gone, and a monster is removed in the middle of a blow at somebody else. The client then plays the blow (`009DFB80`, `00A27B20`, `00A186F0`) and asks for the mount of the own character without a check (`0085B260`, `009DC900`). Our messages at sign-out are the answer to the request and `LogoutFinished`, and neither causes it.

## Verification

- Tests written first, each failed before its change: the bytes of both kinds of spawn, and the end of the mode during a loading.
- Full check on `5927b7d2`: all that ran passed. Not run: two winter boss tests, the GM slot test and seven portal test files, which need files or packages that are not here.
- **Pending:** the official client and the Rust client. Nothing was tried live.

## Next

- Live test, steps in the pull request.
- A way around the closing at sign-out, not built and not tried: remove the monsters in sight just before `LogoutFinished`.
- No migration. The server needs a restart with the new build.
