# Stealth, invisibility and detection

Claude · Handoff · Official-client compatibility, assigned by the coordinator of the night run of 2026-12-25. Hidden players disappear for everybody who cannot detect them, and detection brings them back.

**Branch and pull request:** `feature/stealth`, [draft PR 74](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/74). It builds on `fix/skill-effects`. Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8063756411

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/game/stealth.rs` (new), `visibility.rs`, `action.rs`, `support.rs`, `status.rs`, `inventory.rs`, `target.rs`, `target_support.rs`, `free_pvp.rs`, `passive.rs`, `comp/status.rs`, `sync/system.rs`, `chat/system.rs`, `chat/guild_extras/alliances.rs`, `agent/goal.rs`. In `movement.rs` and `damage.rs` only the check whether a monster can see a player. 30BF, B0BD, B072, 30D0, 3017 to 3019 and 704C keep their layouts.


## Changes

- A hidden player is removed from the view of everybody who may not see them, and comes back with an ordinary spawn message. The own party and players with a matching detection still see them.
- The skills of rogue and wizard, the socket stones, the detection skills, the marks and the five detection potions work. All endings and local choices are in [stealth and detection](../docs/systems/stealth.md). The switches for local choices are in `stealth.rs`, `mod local`.
- Requests about a hidden player get the answer for an ID that does not exist. Area skills skip them. Free PvP and job rules did not change.
- Monsters drop a target that hides and do not choose it. Only the player query in `movement.rs` and `damage.rs` changed.
- A hiding skill stops a running attack.
- Each client gets the token of a buff only once. A buff that started in the frame of a spawn message came twice, in the spawn message and as B0BD, and its icon stayed for good. This also happens on `main` without stealth, for every viewer who walks into sight in that frame. A player whose world was loading could get an own buff twice too. The change is in `fix/duplicate-buff-icon` and merged here, see [its note](2026-12-25-1130-claude-duplicate-buff-icon.md).

The code was written before its tests. With the visibility check switched off, 12 of the 17 stealth tests fail.

## Verification

- `cargo check --locked --workspace`: passes.
- 19 stealth tests pass, five of them with the client data. Two more moved to `buff_icon_tests`. Together with the tests of neighbouring modules 381 passed before `fix/duplicate-buff-icon` was merged, and 107 of a smaller choice after it. 25 more stop at once because they need a test database that was not set. The full suites did not run.
- `-Proximity`, `-MonsterSync` and `-Closed` pass. None of them uses stealth.

A sprint out of stealth failed before the change to the buff messages. Another new test checks that no hit of a monster costs a player health who stays hidden.

Official client: hiding, walking, chat, a weak and a strong potion, the 15 second end, the party view, an attack that ends hiding and a monster that loses its target work with three clients. The sprint icon that stayed was seen there. With the fix it shows exactly once on both clients and goes after 15 seconds. Rust client: not tested.

## Next

- Not tried with the official client: socket stones, detection skills and marks, a song while hidden, a curse on somebody who hides.
- One client stopped with a heap error while two leftover icons were on screen. The client code explains it, but it was not reproduced. How death and rebirth handle leftover icons is read only in part.
- This branch contains `fix/duplicate-buff-icon` and with it `fix/job-outfit-crash` (#68). Merge those two and `fix/skill-effects` (#67) first.
- Open: the meaning of `skc 12 10 0`, the exact slowdown, the second name list of the client (`00710390`) and whether a blow ended hiding on the original server.
- No migration. The server needs a restart.

## Full check

On commit 72ca1b6: 1,053 regular tests, 137 opt-in tests with PostgreSQL and the client data, 19 control panel tests and all 11 recovery scenarios passed. After the merge of `fix/skill-effects`, on 8b8a1f6: 1,054, 139 and 19 tests and all 11 scenarios passed. That merge brought the curse fix, with a check that the caster still sees the target at the release. Main `cb3ff4c` with pull request 60 is merged since then, with one `ParamSet` for `Summons` and `Obstacles` in `handle_action`. On 2fe9c27: 1,067, 146 and 19 tests and all 11 scenarios passed.
