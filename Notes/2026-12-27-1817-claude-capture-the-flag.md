# Capture the flag and the missing arena modes

Claude (RobinNoop) · Handoff · Assigned by the owner, server work for the official client, live check pending. The flag rule, guild and job teams of the battle arena, then the Capture the Flag event.

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8133002566

**Branch and pull request:** `feature/capture-the-flag`

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/game/arena`, `crates/silkroad-protocol/src/{battle_arena,capture_flag,spawn,world}.rs`, `[game.arena]` · `74D3`, `34D2`, `74B2`, `34B1`, `B045`, team bytes in `3013` and `3019`

## Changes

- Flag rule, guild teams and job teams of the battle arena, and Capture the Flag with So-Ok, monsters, key, doors and flag. Rules, packets and local choices: `docs/systems/battle-arena.md` and `docs/systems/capture-the-flag.md`.
- Fix from a test with two players: the score list and "0 : 0" stayed on screen in town. `34D2` code `05` now goes out on the way home and to whoever leaves early. A sign-in clears the screen by itself.
- Fix: the team bytes in `3013` and `3019` name the opponents.
- Fix: the one-way lines of dungeons were read the wrong way round. Only the event cave has them.
- The battle arena has no ranking, because no window of the client asks for one.

## Verification

- Full strict run on this branch with main `b080c0ea` merged: 1638 normal and 321 further tests passed, with the real client data and the database, and all 12 server scenarios. It ended with ALL PASSED. Not run: two winter event tests (newer Media.pk2 needed), one GM test and 7 portal test files (packages missing).
- Two or more connections play a win, a loss, a draw, a disconnect, a death of the carrier, cancelling, too few players, leaving early and both rules side by side.
- An earlier full run had one failure, `packed_tomb_agrees_with_the_client_data`. It passed in six runs of the same build and in the last full run. It counts monsters at random places. By my estimate all six miss the counted region in about 0.5 % of the runs. The branch does not change that code or that test.
- Rust client: not touched, not tested.

## Next

- A restart of the agent is needed. No migration.
- Official client: everything is still to be tested. The steps stand at the end of both system documents. Start with the end of a battle arena match. Also check whether the client stops at a closed door.
- Unknown: whether solo matches of the survival arena need a team byte.
- Owner: tickets or coins as rewards, the reward sizes, the event times, the guild minimum of 9 members.
