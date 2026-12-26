# Job outfit stops the clients nearby

Claude · Handoff · Playtest fault. A player who changes the job outfit no longer stops the official clients nearby. The live check is pending

[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8067770365)

**Branch and pull request:** `fix/job-outfit-crash`, [draft PR 68](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/68)

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/sync/system.rs`, `game/jobs/dress_tests.rs`, `examples/recovery_probe.rs`, `tools/recovery/Test-Recovery1696.ps1`. Packets 3038 and 3039, no layout change

## Changes

- **Order that viewers got (observed in tests).** Despawn 3017/3019/3018, then 3038 (dress) or 3039 (undress) for slot 8 in the same frame, then the new spawn one frame later. A viewer who arrived in the same frame got 3038 before any spawn.
- **Client (read from its code).** The despawn 00DD91E0 calls 00A0CC30, 00D35A00 and 00D36710, which takes the object out of the map at once. 3038 (00DD79F0, lookup at 00DD7AD8) and 3039 (00DD7F10, lookup at 00DD7F93) do not test the result. For an ordinary item both call 00A0C8A0, which reads `[object+392h]` at 00A0C8AC with object 0.
- **Inferred.** That this read is what ended the four clients in the playtest. No crash dump was opened.
- **Fix.** `synchronize_updates` chose its receivers from what the source sees. It now also asks whether the receiver knows the source. This covers every update that goes through it.
- **The same fault elsewhere.** A game master who is hidden and changes equipment. The same check fixes it.

## Verification

- `dress_tests`: four tests. All four fail without the fix and pass with it.
- Two tests in `free_pvp_tests.rs` had viewers who did not know the source. They now see each other.
- Scenario `-Outfit` (new, two connections and a scratch database): on the old build the watcher got a 3038 right after the despawn. It passes with the fix. `-Proximity` and `-Closed` pass.
- One opt-in test of the Ghost Walk had an observer without a `Visibility`. It has one now.
- 1,020 regular tests, 125 opt-in tests with PostgreSQL and the client data, 19 control panel tests and all ten older recovery scenarios passed on `ca9c9a0`.
- Official client: pending. Rust client: not run.

## Next

With three official clients, let a hunter with an alias put the outfit on in a town while two players stand near, and take it off again. Both must stay connected and see the alias, then the real name. No migration. The agent needs a restart.

`fix/job-outfit-crash` merges with `feature/job-trading-1696` and `feature/avatars`. `feature/stealth` changes the same loop in `synchronize_updates` and conflicts there. Keep both checks: whether the viewer knows the source, and whether it can see it.
