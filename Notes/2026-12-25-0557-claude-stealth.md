# Stealth, invisibility and detection

Claude · Handoff · Official-client compatibility, assigned by the coordinator of the night run of 2026-12-25. Hidden players disappear for everybody who cannot detect them, and detection brings them back.

**Branch and pull request:** `feature/stealth`, local only, no pull request. It builds on `fix/skill-effects`. Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8063756411

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/game/stealth.rs` (new), `visibility.rs`, `action.rs`, `support.rs`, `status.rs`, `inventory.rs`, `target.rs`, `target_support.rs`, `free_pvp.rs`, `passive.rs`, `comp/status.rs`, `sync/system.rs`, `chat/system.rs`, `chat/guild_extras/alliances.rs`, `agent/goal.rs`. In `movement.rs` and `damage.rs` only the check whether a monster can see a player. 30BF, B0BD, B072, 30D0, 3017 to 3019 and 704C keep their layouts.


## Changes

- A hidden player is removed from the view of everybody who may not see them, and comes back with an ordinary spawn message. The own party and players with a matching detection still see them.
- The skills of rogue and wizard, the socket stones, the detection skills, the marks and the five detection potions work. All endings and local choices are in [stealth and detection](../docs/systems/stealth.md). The switches for local choices are in `stealth.rs`, `mod local`.
- Requests about a hidden player get the answer for an ID that does not exist. Area skills skip them. Free PvP and job rules did not change.
- Monsters drop a target that hides and do not choose it. Only the player query in `movement.rs` and `damage.rs` changed.
- A hiding skill stops a running attack.

The code was written before its tests. With the visibility check switched off, 12 of the 17 stealth tests fail.

## Verification

- `cargo check --locked --workspace`: passes.
- 17 stealth tests pass, five of them with the client data. Together with the tests of neighbouring modules 377 pass. 25 more stop at once because they need a test database that was not set. The full suites did not run.
- `-Proximity`, `-MonsterSync` and `-Closed` pass. None of them uses stealth.

Official client: not tested. Rust client: not tested.

## Next

- Check with two official clients. The steps are at the end of the system page.
- Open: the meaning of `skc 12 10 0`, the exact slowdown, the second name list of the client (`00710390`) and whether a blow ended hiding on the original server.
- No migration. The server needs a restart.
