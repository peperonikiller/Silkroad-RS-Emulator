# A buff must reach each client once

Claude · Handoff · Official-client compatibility, assigned by the coordinator of the night run of 2026-12-25. A buff that starts in the moment a character comes into sight no longer leaves an icon for good. The live check is pending

[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8071195326)

**Branch and pull request:** `fix/duplicate-buff-icon`, [draft PR 70](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/70). It builds on `fix/job-outfit-crash`, [draft PR 68](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/68), which has to go in first

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/sync/system.rs`, `comp/visibility.rs`, `game/visibility.rs`, `game/join.rs`, `game/action.rs` (visibility of one function), `game/buff_icon_tests.rs` (new). 3019, B0BD and B072, no layout change

## Changes

- **Order that viewers got (observed in tests).** The spawn message with the skill and token of the new buff, then B0BD with the same token in the same frame. It happens on `main` for every viewer who walks into sight as a buff starts on a player or a monster, also for flowers and speed scrolls.
- **Own buffs.** A buff that started while the world of its bearer was loading came at once and again in the list after loading.
- **Client (read from its code).** B0BD (`00DCDA90`) makes a new icon without checking the token. The second entry for a token replaces the first one (`010535D0`), so B072 ends only the second icon. B072 for an unknown token does nothing (`00DCEB80`). When the character goes away, the client takes the token out twice, and the second time it erases the end of its list (`01053910`).
- **Seen with official clients.** On the stealth branch the sprint icon stayed on the other client, two times out of two. One client with two such icons ended with a heap error. That the double entry caused it is inferred. It was not reproduced.
- **Fix.** `Visibility` remembers which tokens the client got in this frame through a spawn message or the list after loading. `synchronize_updates` leaves out a B0BD for such a token, and one for a player whose world is still loading.

## Verification

- `buff_icon_tests`: seven tests with two clients. Six fail without the fix: a start on a player, a start on a monster, a replacement, a flower, a speed scroll and the own buff while loading. The seventh covers a buff that ends, or starts and ends, in the frame of the spawn. It was right before and passes both ways.
- Full run on `8a20293`: 1,027 regular tests, 125 opt-in tests with PostgreSQL and the client data, 19 control panel tests and all 11 recovery scenarios pass.
- `cargo check --locked --workspace` passes. Scenarios `-Proximity` and `-MonsterSync` pass. Neither starts a buff.

Official client: pending. Rust client: not run.

## Next

Let one player use a speed scroll again and again while another official client walks or teleports into sight. The icon has to appear once and go away with the buff. The moment has to fit one frame, so sprinting out of stealth (`feature/stealth`) is the easier check. No migration. The agent needs a restart.
