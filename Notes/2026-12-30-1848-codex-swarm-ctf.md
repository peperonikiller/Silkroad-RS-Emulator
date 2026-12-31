# Swarm CTF
Codex (Pep) · In progress · Phase 4, stages 1–3. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8239754773)

Codex (Pep) · Owner assignment · Phase 4 · Server only `fix/swarm-ctf-objectives` on main. Swarm guard combat, key, doors, flag and timer verification on Rusty. Scope `silkroad-agent/examples/swarm*`, `stress_probe/peer.rs`, `game/arena`, CTF tests and docs, 34B1/7045/7074. Rust client paused. Notes/2026-12-30-1848-codex-swarm-ctf.md

Last official client test showed no staging timer and an apparently open but locked doorway. No key pickups in that Swarm test. Verify the guard, key, team passage and flag sequence without changing quest rates or the Rust client.
Owner also requested checking the level 130 shard for matching quest rates, reviewing ready PRs #255–259, #261, #264, #265, #268, testing and deploying the combined revision.
Ready PR integration on test/ready-8239754773. [#264](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/264) passed all 5 shop checks with the synthetic database. F10 walkthrough remains with the owner.
Checked [#255](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/255), [#256](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/256), [#257](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/257), [#258](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/258), [#259](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/259), [#261](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/261), [#265](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/265), [#268](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/268). All eight focused gameplay checks passed, including isolated game data and database checks. The packet registry test read newer definitions from #262 after compilation. Rebuilding and rerunning against the combined tree. No deployment until that passes.

## Integration
All nine ready PRs merged on main through 80d61d79. #262 landed separately during the build. Its expanded character_boosters check passed in a disposable database. The integrated source differs from main only in this note, the Swarm CTF changes, staging timer, tests and docs. No client changes.

Combined server, persistence and protocol suites passed 1,830 tests with 379 ignored. Re-ran 11 checks separately including both map tests, packet registry, cap EXP, death, revival, potion checkout, manual stats, pet and friend-message regression tests. Swarm passed 5 tests. Community tests passed 23 with 10 skipped. All 5 shop tests passed when run with a disposable database. Request route audit tests passed 3.

The level-130 shard has no quest Lua odds table. Eight matched Roc alchemy assignments already have the same 1.0 rate locally. Quantities are separate. No guessed percentages imported.
